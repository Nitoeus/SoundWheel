<div align="center">
  <img src="src/SoundWheel/Assets/logo.png" width="88" height="88" alt="SoundWheel" />
  <h1>SoundWheel</h1>
  <p>Windows için hızlı ses paneli ve oyun içi ses çarkı — sesleri kısayolla çal, istersen doğrudan mikrofonuna karıştır.</p>
  <p>
    <a href="https://github.com/Nitoeus/SoundWheel/releases/latest"><strong>Download Latest</strong></a> ·
    <a href="LICENSE">GPL-3.0 License</a>
  </p>
</div>

## İndirme

[Releases](https://github.com/Nitoeus/SoundWheel/releases/latest) sayfasından kurulum (`SoundWheel-Setup-*.exe`) veya taşınabilir (`SoundWheel-Portable-*.zip`) paketi indirin. .NET çalışma zamanı pakete dahildir.

## Özellikler

- **Ses Çarkı &amp; Kısayollar:** `Alt + Q` ile oyun içi çarkı aç, `Alt + W` ile durdur, `Alt + C` ile son 5–30 saniyeyi klip olarak kaydet, `Ctrl + K` ile kırp.
- **Mikrofona Karıştırma (APO):** Normal mikrofonun seçili kalırken ses efektlerini Discord ve oyunlara gönderir.
- **RNNoise Gürültü Engelleme:** Mikrofon gürültüsünü temizlerken çaldığın ses efektlerini bozmaz.
- **Auto-PTT &amp; Paketler:** Oyun bazlı otomatik Bas-Konuş desteği, sürükle-bırak ses ekleme (`wav`, `mp3`, `ogg`, `flac`, `m4a`, `wma`) ve `.swpack` paylaşımı.
- **Tema, Dil &amp; Güncelleme:** Açık/Koyu/Sistem teması, Türkçe/İngilizce arayüz ve tek tıkla güncelleme.

> **Discord ipucu:** Mikrofon modülünü kullanırken Discord *Ses ve Görüntü* ayarlarında **Gürültü Engelleme = Yok** ve **Yankı İptali = Kapalı** seçin.

## Derleme

```powershell
# 1. Native mikrofon APO modülü (Visual Studio C++ araçları gerekir)
powershell -ExecutionPolicy Bypass -File native/build.ps1 -RunTests

# 2. Testler (.NET 8 SDK)
dotnet test SoundWheel.slnx --configuration Release

# 3. Portable (.zip) ve Setup (.exe) paketleri
powershell -ExecutionPolicy Bypass -File tools/release.ps1
```

## Lisans

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.
