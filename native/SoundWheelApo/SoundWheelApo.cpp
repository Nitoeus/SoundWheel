// SoundWheel audio processing objects.
//
// System-effect APOs that Windows' audio engine (audiodg.exe) loads as endpoint
// effects (EFX). The same DLL holds two classes:
//
//   Microphone module (capture endpoint): cleans the voice (RNNoise + voice gate),
//   applies the voice equalizer and compressor, then adds whatever SoundWheel.exe
//   writes into the shared ring buffer (see MixShared.h), so every app that records
//   the microphone (Discord, games, ...) receives voice + sounds.
//
//   Headphone module (render endpoint): equalizer, crossfeed and a safety limiter on
//   everything the headphones play.
//
// Effect settings come from the same shared mapping and are only applied while
// SoundWheel.exe is running.
//
// Design rules for code in APOProcess (real-time thread):
//   no allocations, no locks, no blocking calls, no exceptions.

#include <windows.h>
#include <unknwn.h>
#include <sddl.h>
#include <mmreg.h>
#include <audioenginebaseapo.h>
#include <atomic>
#include <new>

#include "ApoLog.h"
#include "MixReader.h"
#include "NoiseSuppressor.h"
#include "Dsp.h"
#include "VoiceFx.h"
#include <vector>

using namespace soundwheel;

// {B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A60} - keep in sync with mic_module/registry.rs
static const CLSID CLSID_SoundWheelApo =
    { 0xb5c9e2a4, 0x6f1d, 0x4c8b, { 0x9a, 0x3e, 0x7d, 0x2f, 0x5e, 0x8c, 0x1a, 0x60 } };

// {B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A61} - headphone (render) module, keep in sync with mic_module/registry.rs
static const CLSID CLSID_SoundWheelOutputApo =
    { 0xb5c9e2a4, 0x6f1d, 0x4c8b, { 0x9a, 0x3e, 0x7d, 0x2f, 0x5e, 0x8c, 0x1a, 0x61 } };

enum class ApoRole { Microphone, Output };

// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
static const GUID kSubtypeFloat =
    { 0x00000003, 0x0000, 0x0010, { 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71 } };

// Signal processing modes (ksmedia.h), defined here to avoid pulling in the KS headers.
static const GUID kModeDefault = { 0xc18e2f7e, 0x933d, 0x4965, { 0xb7, 0xd1, 0x1e, 0xef, 0x22, 0x8d, 0x2a, 0xf3 } };
static const GUID kModeRaw = { 0x9e90ea20, 0xb493, 0x4fd1, { 0xa1, 0xa8, 0x7e, 0x13, 0x61, 0xa9, 0x56, 0xcf } };
static const GUID kModeCommunications = { 0x98951333, 0xb9cd, 0x48b1, { 0xa0, 0xa3, 0xff, 0x40, 0x68, 0x2d, 0x73, 0xf7 } };
static const GUID kModeSpeech = { 0xfc1cfc9b, 0xb9d6, 0x4cfa, { 0xb5, 0xe0, 0x4b, 0xb2, 0x16, 0x68, 0x78, 0xb2 } };
static const GUID kModeMedia = { 0x4780004e, 0x7133, 0x41d8, { 0x8c, 0x74, 0x66, 0x0d, 0xad, 0xd2, 0xc0, 0xee } };

static void LogGuid(const wchar_t* what, REFGUID g)
{
    wchar_t text[64];
    StringFromGUID2(g, text, 64);
    ApoLog(L"%s %s", what, text);
}

static std::atomic<long> g_objects{ 0 };
static std::atomic<long> g_locks{ 0 };

// ---------------------------------------------------------------------------------
// Shared memory (one mapping per audiodg process, shared by all APO instances)
// ---------------------------------------------------------------------------------

namespace {

class SharedMix
{
public:
    // Creates (or opens) the mapping. Called from LockForProcess (not real-time).
    bool Acquire()
    {
        AcquireSRWLockExclusive(&m_lock);
        if (m_refs++ == 0 && m_view == nullptr)
            Open();
        const bool ok = m_view != nullptr;
        ReleaseSRWLockExclusive(&m_lock);
        return ok;
    }

    void Release()
    {
        AcquireSRWLockExclusive(&m_lock);
        if (m_refs > 0 && --m_refs == 0)
            Close();
        ReleaseSRWLockExclusive(&m_lock);
    }

    MixHeader* Header() const { return static_cast<MixHeader*>(m_view); }

    const float* Data() const
    {
        return m_view ? reinterpret_cast<const float*>(static_cast<BYTE*>(m_view) + kHeaderBytes) : nullptr;
    }

private:
    void Open()
    {
        // SYSTEM, LocalService and administrators: full; logged-on users (SoundWheel.exe): read/write.
        // The medium integrity label lets the app write, but no sandboxed program.
        PSECURITY_DESCRIPTOR sd = nullptr;
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            L"D:(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;BA)(A;;GRGW;;;AU)(A;;GRGW;;;IU)S:(ML;;NW;;;ME)",
            SDDL_REVISION_1, &sd, nullptr);
        SECURITY_ATTRIBUTES sa{ sizeof(sa), sd, FALSE };

        m_mapping = CreateFileMappingW(INVALID_HANDLE_VALUE, sd ? &sa : nullptr, PAGE_READWRITE,
                                       0, kMappingBytes, kMappingName);
        const DWORD error = GetLastError();
        if (sd)
            LocalFree(sd);
        if (m_mapping == nullptr)
        {
            ApoLog(L"CreateFileMapping(%s) failed, error %lu", kMappingName, error);
            return;
        }
        ApoLog(L"Shared buffer %s (%s)", kMappingName, error == ERROR_ALREADY_EXISTS ? L"opened existing" : L"created");

        m_view = MapViewOfFile(m_mapping, FILE_MAP_ALL_ACCESS, 0, 0, kMappingBytes);
        if (m_view == nullptr)
        {
            ApoLog(L"MapViewOfFile failed, error %lu", GetLastError());
            CloseHandle(m_mapping);
            m_mapping = nullptr;
            return;
        }

        MixHeader* h = Header();
        if (error != ERROR_ALREADY_EXISTS || h->magic != kMagic)
        {
            // Fresh mapping (zero-filled): write the constant part of the header.
            h->version = kVersion;
            h->sampleRate = kSampleRate;
            h->channels = kChannels;
            h->capacityFrames = kCapacityFrames;
            h->gain = 1.0f;
            MemoryBarrier();
            h->magic = kMagic;
        }
    }

    void Close()
    {
        if (m_view)
            UnmapViewOfFile(m_view);
        if (m_mapping)
            CloseHandle(m_mapping);
        m_view = nullptr;
        m_mapping = nullptr;
    }

    SRWLOCK m_lock = SRWLOCK_INIT;
    long m_refs = 0;
    HANDLE m_mapping = nullptr;
    void* m_view = nullptr;
};

SharedMix g_shared;

// ---------------------------------------------------------------------------------
// The APO
// ---------------------------------------------------------------------------------

class SoundWheelApo final :
    public IAudioProcessingObject,
    public IAudioProcessingObjectRT,
    public IAudioProcessingObjectConfiguration,
    public IAudioSystemEffects2
{
public:
    // The audio engine may create APOs aggregated inside its own object, so the
    // public IUnknown methods delegate to the "outer" unknown, and `m_inner`
    // is the non-delegating IUnknown that owns this object's lifetime.
    SoundWheelApo(IUnknown* outer, ApoRole role) : m_role(role)
    {
        m_inner.self = this;
        m_outer = outer ? outer : &m_inner;
        ++g_objects;
    }

    ~SoundWheelApo()
    {
        if (m_locked)
            UnlockForProcess();
        --g_objects;
    }

    IUnknown* Inner() { return &m_inner; }

    // IUnknown (delegating) --------------------------------------------------------
    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override { return m_outer->QueryInterface(riid, ppv); }
    STDMETHODIMP_(ULONG) AddRef() override { return m_outer->AddRef(); }
    STDMETHODIMP_(ULONG) Release() override { return m_outer->Release(); }

private:
    struct NonDelegatingUnknown final : IUnknown
    {
        SoundWheelApo* self = nullptr;
        STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override { return self->NonDelegatingQueryInterface(riid, ppv); }
        STDMETHODIMP_(ULONG) AddRef() override { return ++self->m_refs; }
        STDMETHODIMP_(ULONG) Release() override
        {
            const ULONG refs = --self->m_refs;
            if (refs == 0)
                delete self;
            return refs;
        }
    };

    HRESULT NonDelegatingQueryInterface(REFIID riid, void** ppv)
    {
        if (ppv == nullptr)
            return E_POINTER;
        *ppv = nullptr;
        if (riid == __uuidof(IUnknown))
        {
            *ppv = &m_inner;
            m_inner.AddRef();
            return S_OK;
        }
        if (riid == __uuidof(IAudioProcessingObject))
            *ppv = static_cast<IAudioProcessingObject*>(this);
        else if (riid == __uuidof(IAudioProcessingObjectRT))
            *ppv = static_cast<IAudioProcessingObjectRT*>(this);
        else if (riid == __uuidof(IAudioProcessingObjectConfiguration))
            *ppv = static_cast<IAudioProcessingObjectConfiguration*>(this);
        else if (riid == __uuidof(IAudioSystemEffects))
            *ppv = static_cast<IAudioSystemEffects*>(this);
        else if (riid == __uuidof(IAudioSystemEffects2))
            *ppv = static_cast<IAudioSystemEffects2*>(this);
        else
        {
            LogGuid(L"QueryInterface: not supported", riid);
            return E_NOINTERFACE;
        }
        static_cast<IUnknown*>(*ppv)->AddRef();
        return S_OK;
    }

    NonDelegatingUnknown m_inner;
    IUnknown* m_outer = nullptr;

public:

    // IAudioProcessingObject -----------------------------------------------------
    STDMETHODIMP Reset() override { return S_OK; }

    STDMETHODIMP GetLatency(HNSTIME* pTime) override
    {
        if (!pTime)
            return E_POINTER;
        // RNNoise batches 10 ms frames and primes ~16 ms of output (see NoiseSuppressor::Reset).
        *pTime = (m_role == ApoRole::Microphone && m_ns.IsReady()) ? 160000 : 0; // 100 ns units
        return S_OK;
    }

    // IAudioSystemEffects2 -------------------------------------------------------
    STDMETHODIMP GetEffectsList(LPGUID* ppEffectsIds, UINT* pcEffects, HANDLE /*Event*/) override
    {
        if (!ppEffectsIds || !pcEffects)
            return E_POINTER;
        *ppEffectsIds = nullptr; // we expose no user-toggleable effects
        *pcEffects = 0;
        return S_OK;
    }

    STDMETHODIMP GetRegistrationProperties(APO_REG_PROPERTIES** ppRegProps) override
    {
        ApoLog(L"GetRegistrationProperties");
        if (!ppRegProps)
            return E_POINTER;
        auto* props = static_cast<APO_REG_PROPERTIES*>(CoTaskMemAlloc(sizeof(APO_REG_PROPERTIES)));
        if (!props)
            return E_OUTOFMEMORY;
        ZeroMemory(props, sizeof(*props));
        props->clsid = m_role == ApoRole::Output ? CLSID_SoundWheelOutputApo : CLSID_SoundWheelApo;
        props->Flags = static_cast<APO_FLAG>(APO_FLAG_SAMPLESPERFRAME_MUST_MATCH |
                                             APO_FLAG_FRAMESPERSECOND_MUST_MATCH |
                                             APO_FLAG_BITSPERSAMPLE_MUST_MATCH);
        wcscpy_s(props->szFriendlyName, m_role == ApoRole::Output ? L"SoundWheel Headphone Effects" : L"SoundWheel Mic Mixer");
        wcscpy_s(props->szCopyrightInfo, L"Copyright (c) 2026 Nitoeus (GPL-3.0)");
        props->u32MajorVersion = 1;
        props->u32MinorVersion = 0;
        props->u32MinInputConnections = 1;
        props->u32MaxInputConnections = 1;
        props->u32MinOutputConnections = 1;
        props->u32MaxOutputConnections = 1;
        props->u32MaxInstances = 0xFFFFFFFF;
        props->u32NumAPOInterfaces = 1;
        props->iidAPOInterfaceList[0] = __uuidof(IAudioProcessingObject);
        *ppRegProps = props;
        return S_OK;
    }

    STDMETHODIMP Initialize(UINT32 cbDataSize, BYTE* pbyData) override
    {
        // APOInitSystemEffects2/3 (Windows 8.1+) carry the signal processing mode of the
        // stream (default, communications, raw, ...). The mixing itself does not depend on
        // it; it is logged so it is visible which kinds of streams load the module.
        if (pbyData != nullptr && cbDataSize >= sizeof(APOInitSystemEffects2))
        {
            const auto* init = reinterpret_cast<const APOInitSystemEffects2*>(pbyData);
            m_mode = init->AudioProcessingMode;
            wchar_t mode[64];
            StringFromGUID2(m_mode, mode, 64);
            ApoLog(L"Initialize: mode %s (%s), discovery only=%d", mode, ModeName(m_mode), init->InitializeForDiscoveryOnly ? 1 : 0);
        }
        else
        {
            ApoLog(L"Initialize (%u bytes of init data)", cbDataSize);
        }
        return S_OK;
    }

    STDMETHODIMP IsInputFormatSupported(IAudioMediaType* pOppositeFormat,
        IAudioMediaType* pRequestedInputFormat, IAudioMediaType** ppSupportedInputFormat) override
    {
        return CheckFormat(pOppositeFormat, pRequestedInputFormat, ppSupportedInputFormat);
    }

    STDMETHODIMP IsOutputFormatSupported(IAudioMediaType* pOppositeFormat,
        IAudioMediaType* pRequestedOutputFormat, IAudioMediaType** ppSupportedOutputFormat) override
    {
        return CheckFormat(pOppositeFormat, pRequestedOutputFormat, ppSupportedOutputFormat);
    }

    STDMETHODIMP GetInputChannelCount(UINT32* pu32ChannelCount) override
    {
        if (!pu32ChannelCount)
            return E_POINTER;
        *pu32ChannelCount = m_channels;
        return S_OK;
    }

    // IAudioProcessingObjectConfiguration ---------------------------------------
    STDMETHODIMP LockForProcess(UINT32 u32NumInputConnections, APO_CONNECTION_DESCRIPTOR** ppInputConnections,
        UINT32 u32NumOutputConnections, APO_CONNECTION_DESCRIPTOR** ppOutputConnections) override
    {
        if (m_locked)
            return APOERR_APO_LOCKED;
        if (u32NumInputConnections != 1 || u32NumOutputConnections != 1 ||
            !ppInputConnections || !ppOutputConnections || !ppInputConnections[0] || !ppInputConnections[0]->pFormat)
            return APOERR_NUM_CONNECTIONS_INVALID;

        UNCOMPRESSEDAUDIOFORMAT format{};
        const HRESULT hr = ppInputConnections[0]->pFormat->GetUncompressedAudioFormat(&format);
        if (FAILED(hr))
            return hr;

        m_rate = static_cast<uint32_t>(format.fFramesPerSecond);
        m_channels = format.dwSamplesPerFrame;
        m_isFloat = format.guidFormatType == kSubtypeFloat && format.dwBytesPerSampleContainer == 4;
        ApoLog(L"LockForProcess (%s): %lu Hz, %lu ch, float=%d, mode %s", RoleName(), m_rate, m_channels, m_isFloat ? 1 : 0, ModeName(m_mode));

        // Allocations happen here, never in APOProcess.
        if (m_role == ApoRole::Microphone)
        {
            const bool nsReady = m_isFloat && m_ns.Prepare(m_rate);
            ApoLog(L"Noise suppressor: %s", nsReady ? L"ready" : L"unavailable for this format");
        }
        m_nsActive = false;
        PrepareEffects();

        if (g_shared.Acquire())
        {
            MixHeader* h = g_shared.Header();
            if (m_role == ApoRole::Microphone)
            {
                m_reader.Attach(h, g_shared.Data());
                InterlockedIncrement(reinterpret_cast<volatile LONG*>(&h->apoInstances));
            }
            else
            {
                m_outAttached = true;
                InterlockedIncrement(reinterpret_cast<volatile LONG*>(&h->apoOutInstances));
            }
        }
        m_locked = true;
        return S_OK;
    }

    STDMETHODIMP UnlockForProcess() override
    {
        if (!m_locked)
            return APOERR_ALREADY_UNLOCKED;
        if (m_reader.IsAttached())
        {
            InterlockedDecrement(reinterpret_cast<volatile LONG*>(&g_shared.Header()->apoInstances));
            m_reader.Detach();
        }
        if (m_outAttached)
        {
            InterlockedDecrement(reinterpret_cast<volatile LONG*>(&g_shared.Header()->apoOutInstances));
            m_outAttached = false;
        }
        g_shared.Release();
        m_ns.Release();
        m_locked = false;
        return S_OK;
    }

    // IAudioProcessingObjectRT ----------------------------------------------------
    STDMETHODIMP_(void) APOProcess(UINT32 u32NumInputConnections, APO_CONNECTION_PROPERTY** ppInputConnections,
        UINT32 u32NumOutputConnections, APO_CONNECTION_PROPERTY** ppOutputConnections) override
    {
        if (u32NumInputConnections < 1 || u32NumOutputConnections < 1 ||
            ppInputConnections == nullptr || ppOutputConnections == nullptr)
            return;

        APO_CONNECTION_PROPERTY* in = ppInputConnections[0];
        APO_CONNECTION_PROPERTY* out = ppOutputConnections[0];
        if (in == nullptr || out == nullptr)
            return;
        const UINT32 frames = in->u32ValidFrameCount;
        const size_t bytes = static_cast<size_t>(frames) * m_channels * sizeof(float);
        float* src = reinterpret_cast<float*>(in->pBuffer);
        float* dst = reinterpret_cast<float*>(out->pBuffer);
        const bool silent = in->u32BufferFlags == BUFFER_SILENT;

        if (!m_isFloat)
        {
            // Should never happen (formats are checked); pass audio through untouched.
            if (dst != src && !silent)
                memcpy(dst, src, static_cast<size_t>(frames) * m_channels * 4);
            out->u32ValidFrameCount = frames;
            out->u32BufferFlags = in->u32BufferFlags;
            return;
        }

        if (silent)
            memset(dst, 0, bytes);
        else if (dst != src)
            memcpy(dst, src, bytes);

        if (m_role == ApoRole::Output)
        {
            const bool processed = ProcessOutput(dst, frames, silent);
            out->u32ValidFrameCount = frames;
            out->u32BufferFlags = (silent && !processed) ? BUFFER_SILENT : BUFFER_VALID;
            return;
        }

        // Clean the voice first, so the sounds mixed in below are never filtered.
        bool cleaned = false;
        MixHeader* header = m_reader.IsAttached() ? g_shared.Header() : nullptr;
        // Like every other effect, noise suppression and the voice gate stop when the app is
        // gone (crash, killed): a closed gate must never keep cutting the voice.
        if (header != nullptr && (header->flags & kFlagNoiseSuppression) != 0 && m_ns.IsReady()
            && AppAlive(header, GetTickCount64()))
        {
            if (!m_nsActive)
            {
                m_ns.Reset();
                m_nsActive = true;
            }
            float strength = header->noiseStrength;
            if (!(strength >= 0.0f)) strength = 0.0f; // also catches NaN
            if (strength > 1.0f) strength = 1.0f;
            float gate = header->gateThreshold;
            if (!(gate >= 0.0f)) gate = 0.0f;
            if (gate > 0.99f) gate = 0.99f;
            m_ns.Process(dst, frames, m_channels, strength, gate);
            header->apoVoiceProb = m_ns.LastVoiceProbability();
            cleaned = true;
        }
        else
        {
            m_nsActive = false;
        }

        // Voice effects (equalizer, compressor) also run before the sounds are mixed in.
        if (header != nullptr)
        {
            if (!silent && ProcessVoiceEffects(header, dst, frames))
                cleaned = true;
            // Silent blocks update the meter too (dst is already zeroed), so it falls instead of freezing.
            header->apoMicPeak = m_meter.Update(dst, frames, m_channels);
        }

        const bool mixed = m_reader.Process(dst, frames, m_channels, m_rate, GetTickCount64()) || cleaned;
        if (!m_loggedProcess)
        {
            // One-time diagnostic (not in steady state, so the real-time path stays clean).
            m_loggedProcess = true;
            ApoLog(L"First APOProcess: %u frames, silent=%d, in-place=%d, attached=%d",
                   frames, silent ? 1 : 0, dst == src ? 1 : 0, m_reader.IsAttached() ? 1 : 0);
        }

        out->u32ValidFrameCount = frames;
        out->u32BufferFlags = (silent && !mixed) ? BUFFER_SILENT : BUFFER_VALID;
    }

    STDMETHODIMP_(UINT32) CalcInputFrames(UINT32 u32OutputFrameCount) override { return u32OutputFrameCount; }

    STDMETHODIMP_(UINT32) CalcOutputFrames(UINT32 u32InputFrameCount) override { return u32InputFrameCount; }

private:
    // ---- Effects -------------------------------------------------------------------

    void PrepareEffects()
    {
        m_dry.assign(static_cast<size_t>(NoiseSuppressor::kMaxBlock) * (m_channels > 0 ? m_channels : 1), 0.0f);
        m_eq.Prepare(m_rate, m_channels);
        m_comp.Prepare(m_rate);
        m_limiter.Prepare(m_rate);
        m_crossfeed.Prepare(m_rate);
        m_meter.Prepare(m_rate);
        m_eqSwitch.Prepare(m_rate);
        m_compSwitch.Prepare(m_rate);
        m_crossSwitch.Prepare(m_rate);
        m_pitch.Prepare(m_rate, m_channels);
        m_robot.Prepare(m_rate, m_channels);
        m_echo.Prepare(m_rate, m_channels);
        m_reverb.Prepare(m_rate);
        m_agc.Prepare(m_rate);
        m_voiceSwitch.Prepare(m_rate);
        m_agcSwitch.Prepare(m_rate);
        m_widthSwitch.Prepare(m_rate);
        m_boost.Reset();
        m_fxLoaded = false;
    }

    static bool AppAlive(const MixHeader* h, uint64_t now)
    {
        const int64_t beat = h->appHeartbeat;
        return beat > 0 && now - static_cast<uint64_t>(beat) < kFxAppTimeoutMs;
    }

    // Reloads the effect parameters when the app changed them (seqlock style: a read
    // that overlapped a write is retried on the next block).
    void RefreshParameters(const MixHeader* h)
    {
        const uint32_t seq = h->fxSeq;
        if ((m_fxLoaded && seq == m_fxSeq) || FxSeqWriting(seq))
            return; // unchanged, or the app is in the middle of writing (retry next block)
        std::atomic_thread_fence(std::memory_order_acquire);
        float gains[kFxBands];
        float preamp;
        if (m_role == ApoRole::Output)
        {
            for (int i = 0; i < kFxBands; ++i) gains[i] = h->outEqGain[i];
            preamp = h->outEqPreamp;
        }
        else
        {
            for (int i = 0; i < kFxBands; ++i) gains[i] = h->micEqGain[i];
            preamp = h->micEqPreamp;
        }
        const float comp = h->micCompAmount;
        const float cross = h->outCrossfeed;
        const float pitch = h->voicePitch;
        const uint32_t voiceFlags = h->voiceFlags;
        const float reverb = h->reverbAmount;
        const float boost = h->micBoostDb;
        const float agcTarget = h->agcTargetDb;
        const float width = h->outWidth;
        std::atomic_thread_fence(std::memory_order_acquire);
        if (h->fxSeq != seq)
            return;
        if (m_fxLoaded)
            m_eq.SetTarget(gains, preamp); // glide: no zipper noise while a slider moves
        else
            m_eq.Set(gains, preamp);
        m_comp.Set(comp);
        m_crossAmount = cross;
        m_pitch.SetSemitones(pitch);
        m_pitchActive = pitch == pitch && (pitch > 0.05f || pitch < -0.05f);
        m_voiceFlags = voiceFlags;
        m_reverbAmount = reverb == reverb ? reverb : 0.0f;
        m_boostDb = boost == boost && boost > 0.0f ? (boost > 20.0f ? 20.0f : boost) : 0.0f;
        m_agcTarget = agcTarget;
        m_width = width;
        m_fxSeq = seq;
        m_fxLoaded = true;
    }

    // Runs `process` on the buffer, cross-fading when the effect is switched on or off.
    template <typename Process, typename Reset>
    bool RunSwitched(FadeSwitch& sw, bool on, float* buffer, uint32_t frames, Process&& process, Reset&& reset)
    {
        bool start = false;
        if (!sw.Begin(on, start))
            return false;
        if (start)
            reset();
        if (sw.IsFullyOn())
        {
            process(buffer);
            return true;
        }
        const size_t samples = static_cast<size_t>(frames) * m_channels;
        if (samples > m_dry.size())
        {
            process(buffer); // never overrun the scratch buffer; skip the cross-fade instead
            return true;
        }
        memcpy(m_dry.data(), buffer, samples * sizeof(float));
        process(buffer);
        sw.Blend(m_dry.data(), buffer, frames, m_channels);
        return true;
    }

    bool ProcessVoiceEffects(MixHeader* h, float* buffer, uint32_t frames)
    {
        if (frames > NoiseSuppressor::kMaxBlock || m_dry.empty())
            return false;
        const uint32_t flags = h->flags;
        const bool alive = AppAlive(h, GetTickCount64());
        RefreshParameters(h);

        // Order: boost -> auto gain -> equalizer -> compressor -> voice changer -> limiter.
        bool any = m_boost.Process(buffer, frames, m_channels, alive ? m_boostDb : 0.0f);
        const bool agcOn = alive && (flags & kFlagAgc) != 0;
        any |= RunSwitched(m_agcSwitch, agcOn, buffer, frames,
            [&](float* b) { m_agc.Process(b, frames, m_channels, m_agcTarget); }, [&] { m_agc.Reset(); });
        h->apoAgcGainDb = agcOn ? m_agc.GainDb() : 0.0f;

        const bool eqOn = alive && (flags & kFlagMicEq) != 0;
        const bool compOn = alive && (flags & kFlagMicCompressor) != 0;
        any |= RunSwitched(m_eqSwitch, eqOn, buffer, frames,
            [&](float* b) { m_eq.Process(b, frames, m_channels); }, [&] { m_eq.Reset(); });
        any |= RunSwitched(m_compSwitch, compOn, buffer, frames,
            [&](float* b) { m_comp.Process(b, frames, m_channels); }, [&] { m_comp.Reset(); });

        const bool voiceOn = alive && (flags & kFlagVoiceFx) != 0;
        any |= RunSwitched(m_voiceSwitch, voiceOn, buffer, frames,
            [&](float* b) {
                if (m_pitchActive) m_pitch.Process(b, frames, m_channels);
                if (m_voiceFlags & kVoiceRobot) m_robot.Process(b, frames, m_channels);
                if (m_voiceFlags & kVoiceEcho) m_echo.Process(b, frames, m_channels);
                if (m_reverbAmount > 0.01f) m_reverb.Process(b, frames, m_channels, m_reverbAmount);
            },
            [&] { m_pitch.Reset(); m_robot.Reset(); m_echo.Reset(); m_reverb.Reset(); });
        if (any)
            m_limiter.Process(buffer, frames, m_channels);
        else
            m_limiter.Reset();
        return any;
    }

    bool ProcessOutput(float* buffer, uint32_t frames, bool silent)
    {
        if (!m_outAttached)
            return false;
        MixHeader* h = g_shared.Header();
        const uint64_t now = GetTickCount64();
        h->apoOutHeartbeat = static_cast<int64_t>(now);
        h->apoOutSampleRate = m_rate;
        h->apoOutChannels = m_channels;
        if (!m_loggedProcess)
        {
            m_loggedProcess = true;
            ApoLog(L"First APOProcess (headphones): %u frames, %u ch", frames, m_channels);
        }
        if (silent || frames > NoiseSuppressor::kMaxBlock || m_dry.empty())
        {
            h->apoOutPeak = m_meter.Update(buffer, frames, m_channels);
            return false;
        }

        const uint32_t flags = h->flags;
        const bool alive = AppAlive(h, now);
        RefreshParameters(h);

        const bool eqOn = alive && (flags & kFlagOutEq) != 0;
        const bool crossOn = alive && (flags & kFlagOutCrossfeed) != 0 && m_channels >= 2;
        bool any = RunSwitched(m_eqSwitch, eqOn, buffer, frames,
            [&](float* b) { m_eq.Process(b, frames, m_channels); }, [&] { m_eq.Reset(); });
        any |= RunSwitched(m_crossSwitch, crossOn, buffer, frames,
            [&](float* b) { m_crossfeed.Process(b, frames, m_channels, m_crossAmount); }, [&] { m_crossfeed.Reset(); });
        const bool widthOn = alive && (flags & kFlagOutWidth) != 0 && m_channels >= 2;
        any |= RunSwitched(m_widthSwitch, widthOn, buffer, frames,
            [&](float* b) { ApplyStereoWidth(b, frames, m_channels, m_width); }, [] {});
        if (any)
            m_limiter.Process(buffer, frames, m_channels);
        else
            m_limiter.Reset();
        h->apoOutPeak = m_meter.Update(buffer, frames, m_channels);
        return any;
    }

    const wchar_t* RoleName() const { return m_role == ApoRole::Output ? L"headphones" : L"microphone"; }

    HRESULT CheckFormat(IAudioMediaType* opposite, IAudioMediaType* requested, IAudioMediaType** supported)
    {
        if (!requested || !supported)
            return E_POINTER;
        *supported = nullptr;

        UNCOMPRESSEDAUDIOFORMAT f{};
        if (FAILED(requested->GetUncompressedAudioFormat(&f)))
        {
            ApoLog(L"Format check: not an uncompressed format");
            return APOERR_FORMAT_NOT_SUPPORTED;
        }
        if (f.guidFormatType != kSubtypeFloat || f.dwBytesPerSampleContainer != 4 || f.dwSamplesPerFrame == 0)
        {
            ApoLog(L"Format check: rejected %.0f Hz, %lu ch, %lu bytes (not float32)",
                   f.fFramesPerSecond, f.dwSamplesPerFrame, f.dwBytesPerSampleContainer);
            return APOERR_FORMAT_NOT_SUPPORTED;
        }

        if (opposite)
        {
            UNCOMPRESSEDAUDIOFORMAT o{};
            if (SUCCEEDED(opposite->GetUncompressedAudioFormat(&o)) &&
                (o.fFramesPerSecond != f.fFramesPerSecond || o.dwSamplesPerFrame != f.dwSamplesPerFrame))
                return APOERR_FORMAT_NOT_SUPPORTED;
        }

        ApoLog(L"Format check: accepted %.0f Hz, %lu ch float32", f.fFramesPerSecond, f.dwSamplesPerFrame);
        // Format queries may also come while the APO is locked; the buffers were sized for
        // the locked format, so only LockForProcess may change the channel count then.
        if (!m_locked)
            m_channels = f.dwSamplesPerFrame;
        requested->AddRef();
        *supported = requested;
        return S_OK;
    }

    static const wchar_t* ModeName(REFGUID mode)
    {
        if (mode == kModeDefault) return L"default";
        if (mode == kModeCommunications) return L"communications";
        if (mode == kModeSpeech) return L"speech";
        if (mode == kModeRaw) return L"raw";
        if (mode == kModeMedia) return L"media";
        return L"other";
    }

    ApoRole m_role = ApoRole::Microphone;
    bool m_outAttached = false;
    std::vector<float> m_dry;
    GraphicEq m_eq;
    Compressor m_comp;
    Limiter m_limiter;
    Crossfeed m_crossfeed;
    PeakMeter m_meter;
    FadeSwitch m_eqSwitch;
    FadeSwitch m_compSwitch;
    FadeSwitch m_crossSwitch;
    float m_crossAmount = 0.0f;
    PitchShifter m_pitch;
    Robot m_robot;
    Echo m_echo;
    Reverb m_reverb;
    AutoGain m_agc;
    FadeSwitch m_voiceSwitch;
    FadeSwitch m_agcSwitch;
    FadeSwitch m_widthSwitch;
    bool m_pitchActive = false;
    uint32_t m_voiceFlags = 0;
    float m_reverbAmount = 0.0f;
    float m_boostDb = 0.0f;
    GainRamp m_boost;
    float m_agcTarget = -20.0f;
    float m_width = 1.0f;
    uint32_t m_fxSeq = 0;
    bool m_fxLoaded = false;
    GUID m_mode = kModeDefault;
    std::atomic<ULONG> m_refs{ 1 };
    bool m_loggedProcess = false;
    bool m_locked = false;
    bool m_isFloat = true;
    uint32_t m_rate = 48000;
    uint32_t m_channels = 1;
    MixReader m_reader;
    NoiseSuppressor m_ns;
    bool m_nsActive = false;
};

// ---------------------------------------------------------------------------------
// Class factory and DLL exports
// ---------------------------------------------------------------------------------

class ClassFactory final : public IClassFactory
{
public:
    explicit ClassFactory(ApoRole role) : m_role(role) {}

    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override
    {
        if (!ppv)
            return E_POINTER;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IClassFactory))
        {
            *ppv = static_cast<IClassFactory*>(this);
            AddRef();
            return S_OK;
        }
        LogGuid(L"ClassFactory: interface not supported", riid);
        *ppv = nullptr;
        return E_NOINTERFACE;
    }

    STDMETHODIMP_(ULONG) AddRef() override { return 2; }   // static object
    STDMETHODIMP_(ULONG) Release() override { return 1; }

    STDMETHODIMP CreateInstance(IUnknown* outer, REFIID riid, void** ppv) override
    {
        if (!ppv)
            return E_POINTER;
        *ppv = nullptr;
        if (outer && riid != __uuidof(IUnknown))
        {
            LogGuid(L"CreateInstance: aggregation requested with", riid);
            return CLASS_E_NOAGGREGATION;
        }
        auto* apo = new (std::nothrow) SoundWheelApo(outer, m_role);
        if (!apo)
            return E_OUTOFMEMORY;
        // Ref count starts at 1 (owned by m_inner); the QI adds the caller's reference.
        const HRESULT hr = apo->Inner()->QueryInterface(riid, ppv);
        apo->Inner()->Release();
        LogGuid(SUCCEEDED(hr) ? (outer ? L"CreateInstance ok (aggregated) for" : L"CreateInstance ok for")
                              : L"CreateInstance FAILED for", riid);
        return hr;
    }

    STDMETHODIMP LockServer(BOOL lock) override
    {
        if (lock) ++g_locks; else --g_locks;
        return S_OK;
    }

private:
    ApoRole m_role;
};

ClassFactory g_micFactory(ApoRole::Microphone);
ClassFactory g_outputFactory(ApoRole::Output);

} // namespace

extern "C" HRESULT __stdcall DllGetClassObject(REFCLSID rclsid, REFIID riid, LPVOID* ppv)
{
    if (!ppv)
        return E_POINTER;
    *ppv = nullptr;
    LogGuid(L"DllGetClassObject riid", riid);
    if (rclsid == CLSID_SoundWheelApo)
        return g_micFactory.QueryInterface(riid, ppv);
    if (rclsid == CLSID_SoundWheelOutputApo)
        return g_outputFactory.QueryInterface(riid, ppv);
    return CLASS_E_CLASSNOTAVAILABLE;
}

extern "C" HRESULT __stdcall DllCanUnloadNow()
{
    return (g_objects == 0 && g_locks == 0) ? S_OK : S_FALSE;
}

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID)
{
    if (reason == DLL_PROCESS_ATTACH)
    {
        DisableThreadLibraryCalls(module);
        ApoLog(L"SoundWheelApo.dll loaded");
    }
    return TRUE;
}
