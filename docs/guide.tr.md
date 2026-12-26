# SoundWheel kılavuzu

[English](guide.md) · **Türkçe** · [README'ye dön](../README.tr.md)

Pencere istendiği an kapatılabilir: kısayollar ve çark çalışmayı sürdürür, saatin yanındaki simge pencereyi yeniden açar. O simgenin menüsündeki "Çıkış" her şeyi kapatır.

## Sesler ve listeler

Dosyaları ya da bütün klasörleri pencereye sürükleyin veya üstteki düğmeleri kullanın. WAV, MP3, OGG, FLAC, M4A ve WMA çalışır. SoundWheel bunları kendi klasörüne kopyalar, bu yüzden asılları taşınabilir ya da silinebilir.

- **Çalma:** sese çift tıklayın, yuvarlak düğmesine basın ya da kısayolunu kullanın.
- **Kısayol:** satırındaki alana tıklayıp yeni tuşa veya tuş birleşimine basın. Çarpı işareti kısayolu kaldırır.
- **Düzey ve hız:** her sesin satırındadır. Hız, sesin tonunu da değiştirir.
- **Sıra:** sesleri yukarı aşağı ya da soldaki başka bir listeye sürükleyin. Listeler de sürüklenebilir.
- Geri kalan her şey için sese **sağ tıklayın** veya üç noktasına basın:
  - "Kes" başını ve sonunu keser. Dosyanın kendisi değişmez.
  - "Döngüde çal" sesi siz durdurana kadar yineler. "Basılı tutunca çal" yalnızca tuşu basılıyken çalar.
  - "Seviyeyi eşitle" sesi öbürleriyle yaklaşık aynı yüksekliğe getirir.
  - "Rastgele varyasyon ekle" ile tek kayıt her seferinde rastgele bir dosya çalar.
  - "Dosyayı yeniden bul" dosyası taşınmış bir sesi yeniden bulur.

Kaldırılan ses veya liste, çıkan bildirimden geri alınabilir. Dosyalar klasörde kalır.

| Penceredeki tuş | |
|---|---|
| Ctrl + F | Ara |
| Yukarı, Aşağı | Ses seç |
| Enter | Çal veya durdur |
| F2 | Yeniden adlandır |
| Ctrl + K | Kes |
| Delete | Listeden kaldır |

## Çark

Kısayolunu (Alt + Q) basılı tutun, sese doğru gidin ve bırakın. Ortadayken bırakırsanız ya da sağ tıklarsanız hiçbir şey çalmaz. Fare tekerleği sonraki sayfayı, son sayfadan sonra da sonraki listeyi gösterir. Bir listenin çarkta görünüp görünmeyeceği kendi menüsünden seçilir.

"Çark ve Kısayollar" bölümünde boyutu, ortada mı imlecin yanında mı açılacağını ve bu sırada oyuna tuş ve fare hareketi gidip gitmeyeceğini seçersiniz. Özel tam ekran kullanan oyunlar çarkın üstünü örter; orada pencere veya kenarlıksız modu kullanın.

## Mikrofon

Mikrofon ayarlarındaki "Kur", o mikrofona bir modül ekler. Windows yönetici izni ister ve ses hizmeti yeniden başladığı için bütün sesler kısa bir an kesilir. Ardından Discord'u veya oyunu yeniden başlatın. Her yerde her zamanki mikrofonunuz seçili kalsın.

- **Durum** o anda başkalarının seslerinizi duyup duymadığını söyler.
- **Mikrofondaki ses seviyesi** sizin duyduğunuzdan bağımsızdır.
- **Ses çalarken kendi mikrofonumu sustur** konuşmanızı değil, yalnızca çalınan sesi gönderir.
- **Arka plan gürültüsünü temizle** konuşmanızı süzer, çalınan sesleri değil. Discord'un gürültü engellemesini kapatın, yoksa seslerinizi de siler.
- **Konuşmadığımda mikrofonu kıs** sözcük aralarındaki klavye ve fare seslerini de keser. Fazla ses geçiyorsa eşiği yükseltin.
- **Kendimi dinle** mikrofonunuzu kulaklığınızda çalar.

"Onarım gerekiyor" yazısı, yeni sürüm yeni bir modül getirdiğinde ya da bir Windows veya sürücü güncellemesi modülü devre dışı bıraktığında çıkar. "Onar" yeniden kurar.

## Bas-Konuş

Oyun veya Discord yalnızca bir tuş basılıyken ses gönderiyorsa burada aynı tuşu seçin. SoundWheel mikrofona ses giderken o tuşu basılı tutar, kısa süre sonra bırakır. Profiller, öndeki programa göre başka bir tuş seçer; programın adını `.exe` olmadan yazın, örneğin `cs2`.

Bazı oyunlar tuşa basan programları yasaklar. Önce kurallara bakın.

## Anlık klip

Açıkken, duyduğunuz her şeyin son 5-30 saniyesi bellekte tutulur. Alt + C bunları "Klipler" listesine kaydeder. Öncesinde diske hiçbir şey yazılmaz. "Kullanılmayanları temizle" artık hiçbir listede olmayan klip dosyalarını sorduktan sonra siler.

Kayıtta başkalarının sesi olabilir. Paylaşmadan önce onlara sorun.

## Paketler

Bir listenin menüsü onu sesleri, emojileri ve ayarlarıyla bir `.swpack` dosyasına kaydeder. Açmak için dosyayı pencereye sürükleyin ya da "Listeler" yazısının yanındaki oku kullanın. Bir pakette en çok 5000 ses ve 2 GB olabilir. Kısayollar pakete girmez.

## Dosyalar ve ayarlar

Her şey `%APPDATA%\SoundWheel` klasöründedir: `settings.json`, kopyalanan sesler (`Sounds`) ve bir günlük. Ayarlardaki "Veri klasörünü aç" burayı gösterir. 1.0 sürümünden önce SoundWheel 2 kullandıysanız onun `SoundWheel 2` klasörü kullanılmaya devam eder. SoundWheel Lite'ın ayarları ve sesleri ilk açılışta kopyalanır.

`SOUNDWHEEL_DATA_DIR` ortam değişkeni başka bir klasör seçer.

## Kaldırma

Kaldırma programı mikrofon modülünün de kaldırılıp kaldırılmayacağını sorar, ardından Windows izin ister. Taşınabilir sürümü kullanıyorsanız programı silmeden önce modülü mikrofon ayarlarından kaldırın. Sesleriniz ve ayarlarınız, siz silene kadar veri klasöründe kalır.
