# SoundWheel

Hafif, hızlı bir Windows ses paneli (soundboard). Ses dosyalarını listelere koy; çift tıkla,
kısayola bas ya da çarkı aç ve çal. Sesler kulaklığında çalar ve istersen mikrofonuna
da karışır: Discord'da, oyunlarda karşı taraf da duyar (normal mikrofonun seçili kalır).

## Özellikler

- **Listeler ve Paketler (`.swpack`)**: istediğin kadar liste, her birine emoji. Sesleri sürükleyerek
  sırala ya da soldaki başka bir listeye taşı. Listeleri ses dosyalarıyla birlikte `.swpack` paketi
  olarak dışa aktar veya sürükle-bırakla içe aktar.
- **Ses ekleme ve Otomatik Düzenleme**: "Ses ekle", "Klasör" ya da dosyaları pencereye sürükleyip
  bırak (`wav`, `mp3`, `ogg`, `flac`, `m4a`/`aac`, `wma`). İsteğe bağlı dosya adı temizleme ve
  otomatik emoji eşleştirme.
- **Otomatik Ses Seviyesi Eşitleme**: listedeki tüm seslerin (veya tek bir sesin) ses yüksekliğini
  aktif RMS analizine göre dengeler; hiçbir ses dosyasından yüksek çalmaz (en fazla %100).
- **Rastgele Çalma ve Varyasyon Grupları**: bir sese birden fazla alternatif ses dosyası (varyasyon)
  bağlayıp her tetiklemede rastgele birini çal, ya da aktif listeden rastgele ses çalma düğmesi/kısayolu kullan.
- **Döngü ve Kesme**: her ses için tek tıkla döngü (Loop) modu; makas düğmesi ya da `Ctrl + K` ile
  dalga formunda başlangıç ve bitişi sürükle, dinle, kaydet (dosyaya dokunulmaz).
- **Anlık Klip Kaydı (`Alt + C`)**: masaüstü, oyun ve Discord seslerinin son 5–30 saniyesini
  WASAPI loopback ile bellekte tutar (~2 MB RAM). Kısayola basınca otomatik "Klipler" listesine
  kaydeder, isteğe bağlı baştaki/sondaki sessizliği kırpar ve bildirimden tek tıkla kırpma editöründe
  açılabilir. Ayarlar → Ses'ten klip depolama alanını görüp kullanılmayan klipleri temizleyebilirsin.
- **Mikrofona gönderme ve Susturma**: alt çubuktaki "Mikrofon" düğmesi. İlk kullanımda Ayarlar →
  Mikrofon'dan modül bir kez kurulur (yönetici izni ister, Windows ses hizmeti yeniden başlar).
  Ayarlar → Mikrofon içinde canlı modül seviye çubuğu, 3 adımlı Discord kurulum kontrolü ve
  "Ses çalarken kendi mikrofonumu sustur" seçeneği bulunur. Modül SoundWheel Studio ile ortaktır;
  Studio açıkken mikrofona o gönderir.
- **Gürültü engelleme (RNNoise)**: Ayarlar → Mikrofon. Modül sesini temizler ve sustuğunda
  mikrofonu kısar; SoundWheel sesleri bundan *sonra* eklenir, filtrelenmez. Discord'un kendi
  gürültü engellemesi sesleri de kestiği için onu "Yok" (ya da Stüdyo modu) yap. Açıkken uygulama
  modüle saniyede iki kez "buradayım" yazar; uygulama kapanınca 3 sn içinde temizleme durur.
- **Otomatik Bas-Konuş (Auto-PTT) ve Oyun Profilleri**: mikrofona ses giderken belirlediğin
  Bas-Konuş tuşunu (fare yan tuşları dahil) otomatik basılı tutar. Ön plandaki oyuna/uygulamaya
  göre (`cs2`, `VALORANT-Win64-Shipping` vb.) ayrı Bas-Konuş tuşu profilleri tanımlanabilir.
- **Çark ve Sayfalama**: `Alt + Q` basılı tut, fareyi bir sese doğru götür, bırak. 12'den fazla ses
  içeren listeler çarkta otomatik sayfalara ayrılır; fare tekerleği sayfalar ve listeler arasında
  geçer, sağ tık iptal eder. İsteğe bağlı ekran ortasında açma ve çark açıkken oyuna giriş engelleme.
- **Kısayollar ve Kırık Dosya Yönetimi**: her sese ayrı kısayol (tıkla ve tuşa bas, sağ tık kaldırır),
  tümünü durdur (`Alt + W`), rastgele çal. Taşınan/silinen dosyalar için tek dosya veya klasör bazlı
  "Yeniden bul (Relink)" desteği.
- **Tema ve Güncelleme**: Sistem / Açık / Koyu tema, vurgu rengi, Windows ile başlat, tepsiye gizle
  ve Ayarlar → Uygulama'dan isteğe bağlı sürüm kontrolü.

## Performans

- Sesler belleğe bir kez çözülür (48 kHz, 16 bit, LRU bellek bütçeli): kısayola basınca disk ya da
  kod çözücü beklenmez. Çarktaki ve kısayollu sesler arka planda önceden yüklenir.
- Ses akışı yalnızca bir şey çalarken açıktır, 20 sn sessizlikten sonra kapanır.
- Klavye kancası kendi yüksek öncelikli iş parçacığındadır; oyunlarda giriş gecikmesi yapmaz.
  Fare yalnızca çark açıkken dinlenir.
- Mikrofon yazıcısı yalnızca ses çalarken çalışır (gerçek zamanlı ses önceliği, 10 ms bloklar);
  son sesten 1 sn sonra durur ve modülü devre dışı bırakır.
- Boştayken zamanlayıcı, ağ isteği ya da yoklama yoktur (gürültü engelleme açıksa yalnızca
  500 ms'de bir modüle küçük bir yazma yapılır; canlı seviye çubuğu yalnızca Ayarlar → Mikrofon
  açıkken çalışır).

## Veriler

`%APPDATA%\SoundWheel Lite\settings.json` (her değişiklik kısa süre sonra otomatik
ve güvenli biçimde yazılır; önceki sürüm `.bak` olarak saklanır). Günlükler `logs`,
kaydedilen klipler `Clips`, içe aktarılan paketler `Packs` alt klasöründedir.
Bildirimlerde ve görev çubuğunda doğru ad ve logo görünsün diye uygulama kendi kimliğini kaydeder:
`HKCU\Software\Classes\AppUserModelId\SoundWheel.Lite` (yalnızca bu kullanıcı) ve veri klasöründe
`icon.png`. SoundWheel Studio ile çakışmaz; ikisi aynı anda kurulu olabilir (aynı kısayolları
kullanmamaya dikkat et).

## Derleme

```powershell
powershell -ExecutionPolicy Bypass -File native/build.ps1 -RunTests   # mikrofon modülü (Visual Studio C++ gerekir)
dotnet test SoundWheel.slnx
powershell -ExecutionPolicy Bypass -File tools/publish.ps1
```

Çıktı: `dist\SoundWheel.exe` (.NET 8 Desktop Runtime gerekir; `-SelfContained`
ile çalışma zamanı da içine gömülür).
