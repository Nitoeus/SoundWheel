using NAudio.CoreAudioApi;
using NAudio.Wave;

namespace SoundWheel.Services.Mic;

/// <summary>
/// Temporary local microphone loopback ("Mikrofonu test et" / Soundcheck) so the user can
/// hear how their microphone sounds (including RNNoise and mixed SoundWheel clips) directly
/// in their headphones. Holds zero audio handles when stopped.
/// </summary>
public sealed class MicPreviewService : IDisposable
{
    private readonly object _gate = new();
    private WasapiCapture? _capture;
    private WasapiOut? _output;
    private MMDevice? _captureDevice;
    private MMDevice? _renderDevice;
    private bool _disposed;

    public bool IsRunning
    {
        get { lock (_gate) return _capture is not null; }
    }

    public event Action<bool>? StateChanged;

    public bool Start(string? captureDeviceId, string? outputDeviceId)
    {
        lock (_gate)
        {
            if (_disposed)
                return false;
            StopLocked();

            try
            {
                _captureDevice = ResolveDevice(captureDeviceId, DataFlow.Capture);
                _renderDevice = ResolveDevice(outputDeviceId, DataFlow.Render);

                var capture = _captureDevice is not null
                    ? new WasapiCapture(_captureDevice)
                    : new WasapiCapture();
                var buffer = new BufferedWaveProvider(capture.WaveFormat)
                {
                    DiscardOnBufferOverflow = true,
                    BufferDuration = TimeSpan.FromMilliseconds(160),
                };

                var output = _renderDevice is not null
                    ? new WasapiOut(_renderDevice, AudioClientShareMode.Shared, useEventSync: true, latency: 40)
                    : new WasapiOut(AudioClientShareMode.Shared, 40);

                capture.DataAvailable += (_, e) =>
                {
                    if (e.BytesRecorded > 0)
                        buffer.AddSamples(e.Buffer, 0, e.BytesRecorded);
                };
                capture.RecordingStopped += (_, _) =>
                {
                    var changed = false;
                    lock (_gate)
                    {
                        if (_capture == capture)
                        {
                            StopLocked();
                            changed = true;
                        }
                    }
                    if (changed)
                        StateChanged?.Invoke(false);
                };

                output.Init(buffer);
                output.Play();
                capture.StartRecording();

                _capture = capture;
                _output = output;
                Log.Info("Mic preview started");
            }
            catch (Exception ex)
            {
                Log.Warn("Mic preview could not start", ex);
                StopLocked();
                return false;
            }
        }

        StateChanged?.Invoke(true);
        return true;
    }

    public void Stop()
    {
        bool wasRunning;
        lock (_gate)
        {
            wasRunning = _capture is not null;
            StopLocked();
        }
        if (wasRunning)
            StateChanged?.Invoke(false);
    }

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed)
                return;
            _disposed = true;
            StopLocked();
        }
    }

    private void StopLocked()
    {
        var capture = _capture;
        var output = _output;
        var capDev = _captureDevice;
        var renDev = _renderDevice;
        _capture = null;
        _output = null;
        _captureDevice = null;
        _renderDevice = null;

        if (capture is not null)
        {
            try { capture.StopRecording(); } catch { }
            try { capture.Dispose(); } catch { }
        }
        if (output is not null)
        {
            try { output.Stop(); } catch { }
            try { output.Dispose(); } catch { }
        }
        if (capDev is not null)
        {
            try { capDev.Dispose(); } catch { }
        }
        if (renDev is not null)
        {
            try { renDev.Dispose(); } catch { }
        }
    }

    private static MMDevice? ResolveDevice(string? id, DataFlow flow)
    {
        if (string.IsNullOrWhiteSpace(id))
            return null;
        try
        {
            using var enumerator = new MMDeviceEnumerator();
            var dev = enumerator.GetDevice(id);
            if (dev.State == DeviceState.Active && dev.DataFlow == flow)
                return dev;
            dev.Dispose();
        }
        catch
        {
        }
        return null;
    }
}
