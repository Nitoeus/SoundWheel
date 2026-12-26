<div align="center">
  <img src="assets/logo.png" alt="" width="96" height="96" />
  <h1>SoundWheel</h1>
  <p><strong>Windows için oyunlarda ve sesli sohbette kullanılan, çarklı ses paneli.</strong></p>
  <p>Bir tuşu basılı tutun, sesi gösterin, bırakın: siz kulaklığınızda duyarsınız,<br />arkadaşlarınız da her zamanki mikrofonunuzdan duyar.</p>
  <p>
    <a href="https://github.com/Nitoeus/SoundWheel/releases/latest"><strong>İndir</strong></a> ·
    <a href="docs/guide.tr.md">Kılavuz</a> ·
    <a href="CHANGELOG.md">Sürüm geçmişi</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><a href="README.md">English</a> · <strong>Türkçe</strong></p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-tr-dark.png" />
    <img src="docs/images/hero-tr-light.png" alt="Emojileri, kısayolları, düzeyi ve hızıyla bir ses listesi" width="1000" />
  </picture>
</p>

## Neler yapar

### Oyunun üstünde çark

<kbd>Alt</kbd> + <kbd>Q</kbd> tuşlarını basılı tutun, sese doğru gidin ve bırakın. İkinci ekran ya da ezberlenecek kısayollar gerekmez. 12'den fazla ses içeren listeler sayfalara ayrılır; fare tekerleği sayfalar ve listeler arasında geçer.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/wheel-tr-dark.png" />
    <img src="docs/images/wheel-tr-light.png" alt="Sekiz sesli çark, biri seçili" width="420" />
  </picture>
</p>

### Doğrudan mikrofonunuza

Küçük bir modül, sesleri her zamanki mikrofonunuza ekler. Sanal kablo kurmanız, Discord'da ya da oyunda başka bir mikrofon seçmeniz gerekmez. Modül isterseniz RNNoise ile sesinizdeki arka plan gürültüsünü de temizler; çalınan seslere dokunmaz.

Oyun ya da sohbet Bas-Konuş istiyorsa SoundWheel ses çalarken o tuşu basılı tutar. Her oyun için ayrı tuş seçilebilir.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/mic-tr-dark.png" />
    <img src="docs/images/mic-tr-light.png" alt="Mikrofon ayarları" width="900" />
  </picture>
</p>

### Sesler istediğiniz gibi

- Her sesin kendi emojisi, kısayolu, düzeyi ve hızı vardır.
- Dosyayı değiştirmeden başını ve sonunu kesin, sesi döngüye alın, yalnızca tuş basılıyken çalın ya da tek bir kaydın birkaç dosyadan rastgele birini çalmasını sağlayın.
- **Anlık klip**, duyduklarınızın son 5-30 saniyesini bellekte tutar ve tek tuşla yeni bir sese dönüştürür. Siz açana kadar kapalıdır.
- Bütün bir listeyi tek bir `.swpack` dosyası olarak paylaşın.
- Açık ve koyu tema, sekiz vurgu rengi, Türkçe ve İngilizce.

Bütün ayrıntılar **[kılavuzda](docs/guide.tr.md)**.

## İndirme

Windows 10 veya 11 (64 bit) gerekir. [Son sürüm](https://github.com/Nitoeus/SoundWheel/releases/latest) sayfasından birini indirin:

| Dosya | |
| --- | --- |
| `SoundWheel-*-Setup.exe` | Kurulum, yönetici izni istemez |
| `SoundWheel-*-Portable.zip` | Taşınabilir, kurulum gerektirmez |

Dosyalar imzalı değildir, bu yüzden Windows SmartScreen uyarı gösterebilir. İndirdiğiniz dosyayı aynı sürümdeki `SHA256SUMS.txt` ile karşılaştırabilirsiniz:

```powershell
Get-FileHash .\SoundWheel-*-Setup.exe
```

## Kullanım

1. Ses dosyalarını pencereye sürükleyin. WAV, MP3, OGG, FLAC, M4A ve WMA çalışır.
2. Başkalarının da duyması için **Ayarlar, Mikrofon** bölümünü açıp mikrofonunuzun yanındaki **Kur** düğmesine basın. Windows bir kez yönetici izni ister.
3. Discord'u ya da oyunu yeniden başlatın ve çalın.

| Tuş | |
| --- | --- |
| <kbd>Alt</kbd> + <kbd>Q</kbd> | Çarkı açmak için basılı tutun |
| <kbd>Alt</kbd> + <kbd>W</kbd> | Bütün sesleri durdur |
| <kbd>Alt</kbd> + <kbd>C</kbd> | Açıksa anlık klibi kaydet |

Tuşların hepsi ayarlardan değişir. Pencereyi kapatınca SoundWheel saatin yanında çalışmayı sürdürür; tamamen kapatmak için oradaki simgeye sağ tıklayın.

## Güncelleme

SoundWheel açılışta ve günde bir kez GitHub'da yeni sürüm olup olmadığına bakar ve yalnızca haber verir. Siz **Güncelle** düğmesine basmadan hiçbir şey indirilmez; kurulum dosyası çalıştırılmadan önce SHA-256 değeriyle doğrulanır. Taşınabilir sürüm bunun yerine indirme sayfasını açar.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/update-tr-dark.png" />
    <img src="docs/images/update-tr-light.png" alt="Ayarlarda yeni sürüm" width="640" />
  </picture>
</p>

## Güvenlik ve gizlilik

- Hesap ve izleme yoktur. SoundWheel seslerinizi ve konuşmanızı bilgisayarınızdan dışarı göndermez. İnternete yalnızca GitHub'da güncelleme aramak için bağlanır; bu da kapatılabilir.
- Kısayolların oyundayken de çalışması için tuş basışlarını görmesi gerekir. SoundWheel bunları yalnızca seçtiğiniz tuşlarla karşılaştırır; yazdıklarınız ne saklanır ne gönderilir.
- Oyunların içine hiçbir şey yüklenmez. Mikrofon modülü Windows'un ses hizmetinde çalışır. İsteğe bağlıdır ve aynı sayfadan kaldırılır.
- Modül kuruluyken hesabınızda çalışan başka programlar da ona ses gönderebilir. Bunu istemiyorsanız modülü kaldırın.
- Bazı oyunlar tuşa basan programları yasaklar. Otomatik Bas-Konuş bunu yapar; açmadan önce oyununuzun kurallarına bakın.
- Ayarlar ve seslerinizin kopyaları `%APPDATA%\SoundWheel` klasöründe kalır; **şifrelenmez**.

## Derleme

[Rust](https://rustup.rs), C++ ile Visual Studio ve [Inno Setup 6](https://jrsoftware.org/isinfo.php) gerekir. Adımlar [SoundWheel geliştirme](docs/development.tr.md) sayfasındadır.

## Lisans

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.

SoundWheel, BSD lisansıyla [RNNoise](https://github.com/xiph/rnnoise) ve MIT ya da Apache 2.0 ile [egui](https://github.com/emilk/egui) kullanır. Bütün parçaların lisansları her indirmenin `licenses` klasöründedir.
