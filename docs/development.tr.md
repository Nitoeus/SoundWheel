# SoundWheel geliştirme

[English](development.md) · **Türkçe** · [README'ye dön](../README.tr.md)

## Hazırlık

1. [Rust](https://rustup.rs) 1.100 veya üstü.
2. "C++ ile masaüstü geliştirme" bölümüyle Visual Studio ya da Build Tools. Rust ve mikrofon modülü bunu kullanır.
3. [Inno Setup 6](https://jrsoftware.org/isinfo.php), yalnızca kurulum dosyası için.

## Derleme ve test

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run -p soundwheel
```

`SOUNDWHEEL_DATA_DIR` ile deneme kopyasının kendi ayarları olur ve kurulu SoundWheel'in yanında çalışır:

```powershell
$env:SOUNDWHEEL_DATA_DIR = "$env:TEMP\SoundWheel-Test"
```

Gerçek ses aygıtlarında çalan veya kaydeden testler yalnızca istenince çalışır:

```powershell
cargo test -p soundwheel-audio -- --ignored
```

Bu, mikrofon modülünü derler ve testini çalıştırır. Programın yanında `SoundWheelApo.dll` yoksa modülü kurmak dışında her şey çalışır:

```powershell
powershell -ExecutionPolicy Bypass -File native\build.ps1 -RunTests
```

Bu, kurulum dosyasını, taşınabilir sürümü ve doğrulama değerlerini `releases/` klasörüne yazar:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

## Yapı

| Klasör | İçerik |
|---|---|
| `crates/` | Sorumluluklarına göre ayrılmış program |
| `native/` | Mikrofon modülü ve RNNoise |
| `locales/` | İngilizce ve Türkçe bütün metinler; her anahtar iki dosyada da vardır |
| `assets/` | Simge, logo ve emoji listeleri |
| `scripts/` | Lisansları toplama ve paketleme |
| `docs/` | Kılavuz ve resimler |

| Paket | Sorumluluk |
|---|---|
| `app` | `engine` parçaları bağlar ve penceresiz çalışır; `ui`, egui ile yapılmış penceredir |
| `platform` | Kısayollar, çark, bildirimler, tepsi simgesi, otomatik başlatma, modülün kurulumu, güncelleme |
| `audio` | Ses çözme, karıştırma, çıkış, anlık klipler ve modülle bağlantı |
| `core` | Ayarlar, listeler, paketler, emojiler, metinler ve çarkın geometrisi; Windows kodu yoktur |

Windows mikrofon modülünü kendi ses hizmetine yükler. Bunun için COM DLL gerekir, bu yüzden modül C++ ile yazılmıştır; sesi işlerken asla beklememeli ve bellek ayırmamalıdır. Program sesleri paylaşılan bellekle gönderir; düzenini iki taraf da tanımlar: `crates/audio/src/mic/protocol.rs` ve `native/SoundWheelApo`.

Modülü kurmak yönetici izni ister. Program yalnızca bu adım için kendini yeniden başlatır, bunun dışında o izinle hiç çalışmaz.

Renkler, boyutlar ve yazı tipleri `crates/app/src/ui/theme.rs` dosyasındadır.

## Sürüm çıkarma

`Cargo.toml` içindeki sürümü değiştirin, `Cargo.lock` da güncellensin diye `cargo check` çalıştırın, `CHANGELOG.md` dosyasının başına bir bölüm ekleyin ve `v1.1.0` gibi bir etiket gönderin. GitHub Actions test eder, derler ve paketleri o bölümü sürüm notu yaparak yayımlar. Program güncellemeleri deponun ve bu dosyaların adından bulur, bu yüzden ikisi de değişmemelidir.

Değişen modülün kaynak dosyasında daha yüksek bir sürüm numarası olmalıdır; kurulu kopyalar o zaman onarım ister.
