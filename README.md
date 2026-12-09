<p align="center">
  <img src="src/SoundWheel/Assets/logo.png" width="96" height="96" alt="SoundWheel" />
</p>

<h1 align="center">SoundWheel</h1>

<p align="center">
  Windows için hafif ve hızlı ses paneli (soundboard).<br/>
  Sesleri kısayolla veya oyun içi çarkla anında çal; istersen doğrudan mikrofonuna gönder.
</p>

<p align="center">
  <a href="https://github.com/Nitoeus/SoundWheel/releases/latest"><img src="https://img.shields.io/github/v/release/Nitoeus/SoundWheel?style=flat-square&color=22C55E" alt="Release" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/.NET-8.0-512BD4?style=flat-square" alt=".NET 8" />
</p>

---

## İndirme

[Releases](https://github.com/Nitoeus/SoundWheel/releases/latest) sayfasından iki sürümden birini indir:

- **Setup (`SoundWheel-Setup-*.exe`)** — Klasik kurulum (Başlat menüsü ve otomatik güncelleme destekli)
- **Portable (`SoundWheel-Portable-*.zip`)** — Kurulumsuz, klasöre çıkar ve çalıştır

> İki paket de .NET çalışma zamanını içinde barındırır; ekstra kurulum gerekmez.

---

## Özellikler

- **Hızlı Çark & Kısayollar** — `Alt + Q` ile oyun içi çarkı aç, seç ve çal; her sese özel kısayol ata.
- **Mikrofona Karıştırma (APO)** — Normal mikrofonun seçili kalırken sesleri Discord ve oyunlara ilet.
- **Gürültü Engelleme (RNNoise)** — Mikrofon sesini temizlerken çaldığın ses efektlerini bozmaz.
- **Otomatik Bas-Konuş (Auto-PTT)** — Ses çalarken Bas-Konuş tuşunu otomatik basılı tutar (oyun bazlı profil desteği).
- **Anlık Klip Kaydı (`Alt + C`)** — Masaüstü/oyun seslerinin son 5–30 saniyesini tek tuşla kaydet ve kırp.
- **Listeler & Paketler (`.swpack`)** — Sürükle-bırakla ses ekle (`wav`, `mp3`, `ogg`, `flac`, `m4a`, `wma`), ses seviyesi eşitle, döngü/kırpma uygula ve listelerini paylaş.
- **Otomatik Güncelleme** — Yeni sürüm yayınlandığında uygulama içinden tek tıkla güncelle.
- **Tema & Dil** — Açık / Koyu / Sistem teması, vurgu rengi, Türkçe ve İngilizce desteği.

---

## Varsayılan Kısayollar

| Kısayol | İşlev |
| --- | --- |
| `Alt + Q` | Ses çarkını aç (basılı tut → seç → bırak) |
| `Alt + W` | Çalan tüm sesleri durdur |
| `Alt + C` | Anlık klip kaydet |
| `Ctrl + K` | Seçili sesi kırpma editöründe aç |

> **Discord ipucu:** Mikrofon modülünü kullanırken Discord → *Ses ve Görüntü* ayarlarında **Gürültü Engelleme = Yok** ve **Yankı İptali = Kapalı** yap; normal mikrofonun seçili kalsın.

---

## Derleme

```powershell
# 1. Mikrofon modülü (Visual Studio C++ araçları gerekir)
powershell -ExecutionPolicy Bypass -File native/build.ps1 -RunTests

# 2. Testler
dotnet test SoundWheel.slnx --configuration Release

# 3. Portable (.zip) ve Setup (.exe) paketlerini oluştur
powershell -ExecutionPolicy Bypass -File tools/release.ps1
```
