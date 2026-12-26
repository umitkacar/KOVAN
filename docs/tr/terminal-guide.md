[KOVAN](../../README.tr.md) / [Belgeler](README.md) / [English](../terminal-guide.md)

# Terminal rehberi

[Gezinti](#gezintiye-çıkın) · [Çalışma alanı](#çalışma-alanı) · [Klavye](#klavye-rehberi) · [İç yapı](#nasıl-çalışır) · [Derleme](#her-iki-bileşeni-derleyin)

| Neredesiniz? | Çalıştırın | Ne olur? |
| --- | --- | --- |
| Sıradan bir kabukta | `kovan` | Yerel oturumları, kabuk panellerini ve ajanları Home ekranında görürsünüz |
| tmux içinde | `kovan open` | Bu pencereye kenar çubuğu eklenir, odağınız yerinde kalır |
| Bir çalışma alanına dönerken | `kovan start` | Ana çalışma alanı doğrudan başlar ya da sürer |
| Bir projeye başlarken | `kovan start studio` | Adlandırılmış bir çalışma alanı oluşur ya da ona dönersiniz |
| Durumlara bakarken | `kovan list` | O anki oturumu JSON olarak okursunuz |
| Karar bekleyeni ararken | `kovan next` | Odak sizi bekleyen ilk panele, yoksa biten bir panele geçer |
| Bir görevi izlerken | `kovan -L kovan flow studio desk` | Uygun çalışanlar, okunmamış olaylar ve görev konuşmaları tek [canlı görünümde](flow.md) |
| İşleri düzenlerken | `kovan board` | Dört sütunlu görev panosu açılır |
| Bir değişikliği okurken | `kovan review` | İzlenen dosyalardaki, commit için hazırlanmamış değişiklikleri incelersiniz |
| Canlı bilgisayarları karşılaştırırken | `kovan machines machines.toml` | Bilgisayar adıyla birlikte hedeflerin güncel listesi |
| Birden çok sunucuyu izlerken | `kovan desk --machines machines.toml` | Ayarladığınız bütün bilgisayarlar. Yazmayı bilgisayar başına `input = true` ile açın |
| İsteğe bağlı yerel listeye bakarken | `kovan roster` | mesh-list kuruluysa yalnızca okunan bir görünüm |
| Bir siteyi önizlerken | `kovan browse` | Linux'ta isteğe bağlı WebKit penceresi |

Kalıcı bir kullanıcı kurulumu için, Cargo ilk kez indirdikten sonra `make install` çalıştırın ve `$HOME/.local/bin` klasörünü PATH'e ekleyin. Başka bir konum için [kurulum ve güncellemeye](install.md) bakın. Var olan farklı bir kurulumun üzerine yazılmaz.

## Gezintiye çıkın

![GNOME Terminal'de dar KOVAN kenar çubuğu: üstte pencereler, altta ajanların listesi.](../compact.png)

*Örnek tamamen bilgisayarınızda çalışır. Üç konuşma da yerel örneklerdir.*

1. Örnek bir panelde **Enter**'a basın. Örnek sırayla sizi bekliyor, çalışıyor, bitti ve beklemede durumlarına geçer. Gerçek bir ajan başlatılmaz.
2. Kenar çubuğunu seçmek için **Tab**'a, yalnızca sizi bekleyenleri görmek için **n**'ye basın.
3. **Esc**'e basın, **/api** yazın ve eşleşen panele geçmek için bir kez **Enter**'a basın. Kenar çubuğundayken **Tab** önceki terminale döner.
4. Panoyu aynı üç örnekle denemek için ikinci bir kabukta `kovan -L kovan-demo -t demo board` çalıştırın.
5. Örneği kapatmak için içindeyken **q**'ya basın. Kenar çubuğundaki **q** yalnızca kenar çubuğunu kapatır; yeniden açmak için bir örnekte **Tab**'a basın.

Örnekler kendi `kovan-demo` soketini ve `demo` oturumunu kullanır. O oturumu yalnızca denemeler için ayırın.

## Çalışma alanı

### Tek pencere, iki yüzey

> [!IMPORTANT]
> **tmux sunucusunu başkalarıyla mı paylaşıyorsunuz?** Ona istemci bağlamadan izlemek için `kovan desk` kullanın. [#17](https://github.com/umitkacar/kovan-z/issues/17) kaydındaki hatayı taşıyan eski sürümlerde, kendi yollarınızla `kovan -S /absolute/socket desk --groups teams.toml --monitor` gerekir.

Odağı ya da pencere boyutunu değiştirmeden kimin size ihtiyacı olduğunu görmek için `kovan desk` çalıştırın. Kendi sunucunuzda `kovan desk --interactive`, ekip listesini solda, canlı bir terminali sağda tutar. Her `[[machine]]` kaydı başlangıçta yalnızca izler. `input = true` ayarını yalnızca yazmak istediğiniz kişisel bir bilgisayar için yapın. Yönetilen bilgisayarlar etkileşimli bağlanmayı her zaman reddeder.

- **F9** odağı soldaki listeye (ray) taşır. Aramak için **/** yazın, geçmek için **Enter**'a basın. **F10** terminale döner.
- **Ctrl-b d** sağdaki istemciyi ayırır. Görünümü kapatmak için rayda **q**'ya basın. tmux ön ekini değiştirdiyseniz **Ctrl-b** yerine kendi tuşunuzu kullanın.
- Doğrudan girmek için `kovan -L default -t studio desk` çalıştırın. Kişisel bir gruplamayı kullanmak için `--groups teams.toml` ekleyin.
- Ray, seçilen sunucunun oturumlarını listeler. Yeni açılan özel gösterim sunucusu yalnızca görünümün sahibidir. Paylaşılan bir oturuma bağlı öteki tmux istemcileri, o oturumda pencere seçiminin değiştiğini yine de görebilir.
- Etkileşimli masa en az 60 sütun ister. İzleme görünümü daha dar bir pencerede çalışabilir. KOVAN'ın yönettiği oturumların zaten kendi kenar çubuğu vardır.

### Bildiğiniz terminalden başlayın

**Home** için tmux dışında `kovan` çalıştırın. Ajan açmadan, kanca kurmadan ya da uzak bir bilgisayara bağlanmadan yerel `default` ve `kovan` soketlerini okur. Belli bir tmux sunucusuna bakmak için `kovan -L NAME home` ya da `kovan -S SOCKET home` kullanın. Liste üç saniyede bir yenilenir. Etiketler ve süreç adları hemen görünür. Çalışma alanını açmak için bir satıra tıklayın ya da yalnızca okunan önizleme için **p** kullanın. Bağlanacaksanız Home'u sıradan bir terminalde başlatın ki istemciler iç içe geçmesin.

| Tuş | Home ekranında |
| --- | --- |
| **0** · **1–9** | Bütün oturumları göster ya da bir çalışma alanı seç |
| **↑ ↓** · **j k** | Seçimi taşı |
| **/** · **n** | Ara ya da yalnızca sizi bekleyenleri göster |
| **Enter** · panele tıklama | Seçileni izle ya da yönetilmeyen kişisel bir KOVAN oturumuna bağlan |
| **p** · **Esc** | Yazmadan önizle, sonra listeye dön |
| **o** ya da **Aç** | Seçilen terminali, masanın yazma kuralına göre aç |
| **N** · **w** · **d** | Ajan başlat, yerel kabuk başlat ya da çevrimdışı örneği dene |
| **s** | SSH hedefi yaz. Enter bağlanır, Esc vazgeçer |
| **?** · **q** | Yardımı göster ya da çık |

Home'u atlamak için `kovan start`, `kovan` soketinde `main` oturumunu başlatır ya da sürdürür. Yeni yönetilen sunucu boş bir tmux ayarı kullanır. Yönetilen oturum fareyi açar ve KOVAN'ın durum satırını koyar. **Ctrl-b d** ayrılır; dönmek için aynı komutu yeniden çalıştırın.

Kendi tmux düzeniniz mi var? Kenar çubuğunu istediğiniz pencerede `kovan open` kullanın. KOVAN genel seçeneklere dokunmaz. Aynı oturumdaki bütün pencereler aranabilir. Pencere seçmek, o tmux oturumunu paylaşan öteki istemcileri de etkiler.

Kullandığınız ajanı her zamanki gibi başlatın. Linux'ta KOVAN, önde çalışan tek bir Bash → Node → Codex zincirini de tanıyabilir. Öndeki süreç belirsiz değilse Node başlatıcısının altındaki ajanı da bulabilir. Ayrı bir ön süreci olmayan, yalnızca Node ile çalışan ajanlar kabuk gibi görünebilir. Bir sarmalayıcı kendi süreç adını gizliyorsa onu başlatmadan önce panelin etiketini ve ajanını yazın.

```sh
tmux set-option -p @kovan-name reviewer
tmux set-option -p @kovan-agent codex
```

`kovan start` ile açılan bir oturumda `tmux`, `server exited unexpectedly` diyebilir: sisteminizin tmux'u orada daha eskidir, örneğin Ubuntu 24.04'te. Yerine `~/.local/lib/kovan/tmux` yazın. [Oturum ve hedef hataları](troubleshooting.md#oturum-ve-hedef-hataları)

Araç değiştirirken bunları `tmux set-option -pu @kovan-name` ve `tmux set-option -pu @kovan-agent` ile kaldırın.

### Yazmak için terminal açın

Home, paylaşılan sunucular için her genişlikte izleme görünümü açar. `kovan` ve `kovan-demo` sunucuları, soketlerini bir etkinlik dosyası yönetmiyorsa doğrudan yazmaya açılır. Doğrudan bağlantıdan **Ctrl-b d** ile, izleme görünümünden **q** ile ayrılın.

Bağlanmadan bir panele bakmak için **p**'ye basın. Önizleme yalnızca okunur. **Aç**, **Enter** ya da **o** seçilen çalışma alanını açar. **Esc** geri döner. Yönetilmeyen kişisel bir sunucuda yazmak istiyorsanız `desk --interactive` kullanın. Önizlemede yazılan sıradan metin hiçbir yere iletilmez.

### Yazı boyutu

GNOME Terminal'de yazıyı büyütmek, küçültmek ve sıfırlamak için **Ctrl + artı**, **Ctrl + eksi** ve **Ctrl + 0** kullanın. Aynı seçenekler terminalin menüsünde de vardır. Uyumlu, yerel GNOME Terminal X11 masaüstlerinde yeterli genişlik varsa Home ve kenar çubuğu yazı boyutu düğmelerini gösterir: küçült, sıfırla, büyüt. SSH oturumunda kendi terminalinizin yakınlaştırma tuşlarını kullanın.

Bu isteğe bağlı düğmeler, odaktaki pencerenin GTK eylemlerini `gdbus`, `xprop` ve `xdotool` ile kullanır. Home ve kenar çubuğu, metin girişi dışında **+**, **-** ve **=** tuşlarını da kabul eder. Hiçbir genel profil ayarı değişmez. Wayland'da, SSH'de ya da başka bir terminalde o terminalin kendi tuşlarını kullanın. **Ctrl-b z** ise yazının değil, tmux panelinin boyutunu değiştirir.

### Çalışma alanını gruplayın

Var olan pencereleri adlarını değiştirmeden, taşımadan ya da yeniden başlatmadan gruplayın. İçinde özel adlar varsa `teams.toml` gibi yerel bir dosyayı projenin dışında tutun.

```toml
[[group]]
name = "Arayüz"
session = "studio"
windows = ["design", "accessibility"]

[[group]]
name = "Öteki studio panelleri"
session = "studio"
```

```sh
kovan -L kovan home --groups teams.toml
kovan -L kovan home --groups teams.toml --json
```

Gruplar, oturum ve pencere adlarıyla dosyadaki sırayla ve birebir eşleşir. Her panel bir kez görünür. Pencere listesi olmayan bir grup, o oturumun kalan panellerini alır. Eşleşmeyen paneller kendi oturumlarının altında durur. JSON biçimi, bağlanmadan tek seferlik bir liste verir. Dosyadaki değişiklikler için Home'u yeniden açın.

### Paneli kaybetmeden iş planlayın

![KOVAN görev panosu: ödeme testleri yapılıyor sütununda, bir etiket kararı incelemede, sürüm notları bitti sütununda.](../board.png)

Her kart, canlı ya da saklanmış bir tmux panelini gösterir. `%2` yerine `kovan list` çıktısındaki panel kimliğini yazın.

```sh
kovan task %2 "Ödeme akışını incele"
kovan lane %2 review
kovan board
kovan board --print
kovan lane %2 auto
kovan task --clear %2
```

Panoda gezinmek için **h j k l** ya da **ok tuşlarını**, sütun vermek için **1–4** tuşlarını, kendiliğinden yerleşime dönmek için **0** tuşunu, panele geçmek için **Enter**'ı kullanın. Çıkmak için **q**'ya basın.

Kendiliğinden yerleşim, çalışan panelleri **Yapılıyor**, sizi bekleyen ya da kapalı panelleri **İnceleme**, açıkça bittiği bildirilenleri **Bitti**, kalanları **Yapılacak** sütununa koyar. Elle yerleştirme kartın sütununu değiştirir, ajanın durumunu değiştirmez. Başlıklar ve elle verilen sütunlar tmux panelinin seçeneklerinde durur ve panelle birlikte kaybolur.

### İşi başka bir panele devredin

![Bir devrin yolu: kovan handoff bekleyen bir kayıt oluşturur, kovan accept niyeti "assigning" olarak saklar ve tmux başlığı yazınca "accepted" yapar, kovan cancel geri çeker, kovan restore ise kayıtlı bir görevi boş bir panele yeni bir kayıt olarak kopyalar.](../img/handoff-lifecycle.png)

Kimin yanıt beklediğini görün, tek bir paneli bekleyin ya da açık bir inceleme isteği bırakın. Bütün komutlar model API'si olmadan çalışır. Aşağıdaki `%2` ve `%5` yerine aynı oturumdan iki canlı panelin kimliğini yazın.

```sh
kovan inbox
kovan inbox --all --json
kovan wait %2 --until blocked,done --timeout-ms 30000 --json
kovan task %2 "Ödeme toplamlarını denetle"
kovan handoff %2 %5 --note "Fişi sepetle karşılaştır" --stage verify
```

Son komut bir devir kimliği yazar. `ID` yerine o değeri kullanın. Gönderen panel görevini korur. İsteği bir insan kabul eder ya da geri çevirir. KOVAN alıcı panele asla yazmaz ve ajan başlatmaz.

```sh
kovan history ID
kovan accept ID
kovan history --json
```

- **Gelen kutusu**; sizi bekleyen panelleri, saklanmış kapanışları, açık istekleri ve bitenleri sıralar. Devir notlarını ve ham ekran metnini göstermez. Tek oturum için `-t SESSION`, tek sunucu için `inbox --all` kullanın. Yalnızca dört saat ve daha uzun bekleyen devirler için `--stale` ekleyin. Eksik kalan taramalar sıfırdan farklı kodla biter.
- **Bekleme**, `working,idle,blocked,done,down,unknown` durumlarından bir ya da birkaçını kabul eder. Durum tutunca 0, süre dolunca (varsayılan 30 saniye) 124, eksik panel de içinde olmak üzere hatalarda 1 ile biter. `down` yalnızca saklanmış bir kapanış için sayılır.
- **Devir**; `discover`, `build` (varsayılan), `verify` ve `decide` aşamalarını destekler. Aşamalar yalnızca etikettir. Bir görevi, çalıştırma izni vermeden farklı araçlar arasında aktarabilirsiniz. Bir isteği kapatmak için `kovan cancel ID` kullanın; sunucu kapandıktan sonra kalan eski bir istek için de çalışır. Geri çevirmek hiçbir paneli temizlemez.
- **Geri getirme**: `kovan restore ID %7`, başlığı boş bir panele kopyalar ve asıl kaydın kimliğini yazar. Notu geçmişte okuyun. Ajan konuşmaları, süreçler ve kabuk durumu hiçbir zaman geri getirilmez. Her geri getirme ayrı bir kayıt oluşturur. Yarıda kalmış bir güncelleme `assigning` gösteriyorsa alıcı panele bakın ve o kayıtta `kovan accept ID` komutunu yeniden çalıştırın.
- **Saklama** için `$XDG_STATE_HOME/kovan/handoffs.json` ya da `~/.local/state/kovan/handoffs.json` kullanılır. Bu özel, düz metin dosyada başlıklar, notlar, aşamalar, zamanlar ve yerel hedef kimlikleri bulunur. Notlara gizli bilgi yazmayın. Geçmiş, yerel sunucuların hepsini kapsar. `-t` ile geçmiş, sunucu kapalıyken bile kayıtlı oturum adına göre süzülür; canlı gelen kutusu ise oturumun yeni adını izler.

### Kaydedilmiş gelen kutularını karşılaştırın

Her bilgisayarda gelen kutusunu dışa aktarın ve dosyaları her zamanki aktarma yolunuzla bir araya getirin. Etiketler ve görev başlıkları göründüğü için özel bir klasör kullanın. Örneğin ilk bilgisayarda `kovan inbox --all --json > studio.json` çalıştırın. İkinci bilgisayarınkini de aldıktan sonra:

```sh
kovan fleet studio=studio.json lab=lab.json
kovan fleet studio=studio.json lab=lab.json --html > overview.html
```

Metin görünümü ve tek dosyalık HTML görünümü, dışa aktarıldığı andaki yaşı gösterir. İkisi de ağ bağlantısı kurmaz. Görünümü güncellemek için dosyaları yenileyin. Bilgisayar adlarını siz verirsiniz.

### Kodu ve pull request'leri inceleyin

```sh
kovan review
kovan review --staged
kovan review --prs --repo umitkacar/kovan-z
kovan review --pr 1 --repo umitkacar/kovan-z
```

Dosyalar arasında geçmek için **n / p**, kaydırmak için **j / k**, yana kaydırmak için **h / l**, yardım için **?** kullanın. Çıktıyı bir boruya verirseniz düz metin yazılır. Yerel inceleme Git kullanır. İsteğe bağlı GitHub görünümleri, ayarladığınız [GitHub CLI](https://github.com/cli/cli) ile çalışır ve yalnızca okur. Liste en çok 50 açık istek gösterir. Bilgiler ve değişiklikler ayrı isteklerle gelir; yüklenirken değişebilirler.

### Yerel bir uygulamayı önizleyin

<details>
<summary>Linux tarayıcı penceresi · ekran görüntüsü ve gerekenler</summary>

![KOVAN WebKit tarayıcısı, yerel karşılama sayfasını ve klavye kısayollarını gösteriyor.](../browser.png)

```sh
kovan browse
kovan browse http://localhost:3000
```

Bu, geçici bir WebKit oturumuyla ayrı bir GTK penceresi açar. Adres için **Ctrl-L**, yenilemek için **Ctrl-R**, çıkmak için **Ctrl-Q** kullanın. HTTPS'yi ve bu bilgisayardaki HTTP adreslerini kabul eder. Açtığınız siteler ağ isteği yapabilir.

İsteğe bağlı tarayıcı; Linux'ta grafik masaüstü ve PyGObject, GTK 3 ve WebKit2GTK 4.1 içeren Python 3 ister. Ubuntu'daki paketler `python3-gi`, `gir1.2-gtk-3.0` ve `gir1.2-webkit2-4.1`. Terminalin kendisi GTK'ya bağlı değildir.

</details>

### SSH ile bir oturumu sürdürün

```sh
kovan remote --print build-box studio
kovan remote build-box studio
```

İlk komut, bağlanmadan yalnızca çalıştırılacak komutu yazar. İkincisi, adını verdiğiniz bilgisayarda `kovan start studio` çalıştırmak için [OpenSSH](https://github.com/openssh/openssh-portable) kullanır. Önce SSH kısa adını ayarlayın ve uzak bilgisayara KOVAN'ı kendi istemcisiyle kurun. O oturumun sahibi uzak bilgisayardır. Açıkça ayarladığınız bilgisayarları birlikte listelemek için [makineler masasını](machines.md) kullanın.

## Klavye rehberi

| Tuş | Kenar çubuğunda |
| --- | --- |
| **↑ ↓** ya da **j k** | Terminalin odağını değiştirmeden seçimi taşı |
| **Enter** ya da tıklama | Seçilen panele geç |
| **/** | Ad, ajan, durum, panel kimliği ya da pencere ara |
| Ararken **Enter** | Seçilen eşleşmeye tek adımda geç |
| Kenar çubuğunda **Tab** | Önceki panele dön |
| **Esc** | Süzgeci temizle, yardımı kapat ya da kenar çubuğundan çık |
| **n** | Yalnızca sizi bekleyen, kapalı ve okunmamış olanları göster |
| **a** | İlgi bekleyen görünür satırlar arasında dolaş |
| **?** | Yardımı göster ya da gizle |
| **r** | Şimdi yenile |
| **q** | Kenar çubuğunu kapat |

## Nasıl çalışır?

![Etkileşimli kipte ray ile bir tmux istemcisi aynı pencereyi paylaşır. Algılayıcı panel durumunu okur, defter devirleri yerelde saklar.](../img/architecture.png)

| Katman | Sorumluluğu | Uygulama |
| --- | --- | --- |
| Terminal | Oturumlar, pencereler, PTY'ler, ekran geçmişi ve odak | [tmux C çekirdeği](../../vendor/tmux) |
| Gözlem | Oturum listesi, ekran okumaları ve başlık değişikliği bildirimleri | [Rust aktarımı](../../src/mux.rs) · [Olay dinleyicisi](../../src/watch.rs) |
| Algılama | Ajanı tanıma, kural seçme ve temkinli geri dönüş | [Algılayıcı](../../src/detect) · [22 tanım dosyası](../../src/detect/manifests) |
| Eşgüdüm | Kısa ömürlü durum bildirimleri ve elle görev sahipliği | [Yaşam döngüsü](../../src/mux/lifecycle.rs) · [Görevler](../../src/mux/tasks.rs) |
| Flow | Kalıcı görev döngüsü, sorular, yaşam işaretleri ve alındılar | [Düzenleyici](../../src/mux/machines/flow.rs) · [Masa](../../src/mux/machines/flow/desk.rs) |
| Devirler | İnsanın onayladığı görev aktarımı, yerel geçmiş ve anlık görüntüler | [Defter](../../src/mux/journal.rs) · [Gelen kutusu](../../src/mux/inbox.rs) · [Bekleme](../../src/mux/wait.rs) · [Fleet](../../src/mux/fleet.rs) |
| Arayüz | Kenar çubuğu, pano, değişiklik ekranı ve örnekler | [Kenar çubuğu](../../src/sidebar.rs) · [Pano](../../src/board.rs) · [İnceleme](../../src/review.rs) · [Örnek](../../src/sample.rs) |

Kenar çubuğu tmux'taki başlık değişikliklerini dinler ve art arda gelenleri birleştirir. Düzenli okumalar, yalnızca metinde görünen hareketi ve dinleyicinin yeniden kurulduğu boşlukları kapatır. KOVAN, tanıdığı ajanların görünen ekranını okur. Panel etiketleri ve kural adları JSON'da yer alır; ham başlıklar ve ekran içeriği yer almaz.

### Durum etiketleri

| Etiket | Anlamı |
| --- | --- |
| **ÇALIŞIYOR** | Ajan çalıştığını bildiriyor ya da bir çalışma kuralına uyuyor |
| **SİZİ BEKLİYOR** | Bir soru, onay ya da başka bir istek yanıt bekliyor |
| **BEKLEMEDE** | Hazır olduğunu gösteren bir işaret uydu. Yalnızca genel bir Codex başlığı yetmez |
| **BİTTİ** | Bittiği bildirildi ya da açık bir bitiş satırı uydu |
| **OKUNMADI** | Bu kenar çubuğu, arka planda biten bir iş ya da çalışmadan beklemeye geçiş gördü |
| **KAPALI** | tmux, süreci sona ermiş bir paneli saklıyor |
| **TERM** | Bilinen bir ajan tanınmadı; sıradan bir kabuk |
| **BELİRSİZ** | Durum anlaşılamadı; örneğin taze bir bildirim olmadan geriye kaydırılmış bir ekran |

Okunmadı işareti yalnızca o kenar çubuğuna aittir. Panele geçmek sonucu görüldü sayar; komut satırındaki listeyi okumak saymaz. Kaldırılan paneller kaybolur. Durum, nereye bakacağınızı gösteren bir ipucudur. Bir işin başarılı olduğunu kanıtlamaz ve yazma izni vermez.

### Yaşam döngüsü işaretleri

Kendi tmux panelinin içinde çalışan bir program durumunu açıkça bildirebilir. KOVAN genel ajan kancaları kurmaz.

```sh
kovan report claude working
kovan report claude blocked
kovan report claude done
kovan report clear
```

Bildirimler 30 saniye sonra geçerliliğini yitirir. Uzun süren bir işareti yenileyin, araç değiştirirken temizleyin. Taze bir bildirim kopyalama kipinde de görünür. Saklanan ölü bir panel her zaman KAPALI görünür. Bildirim yoksa ekran algılayıcısı kopyalama kipinde durur. Tek bir ekranı ayrıca denemek için: `printf 'Allow command?\n' | kovan classify --agent codex`.

### Belli bir çalışma alanını seçin

```sh
kovan -L kovan -t studio list
kovan -L kovan -t studio next
kovan -L kovan -t studio board
```

Özel bir soket için `-S /absolute/socket`, paylaşılan bir sunucuda oturum seçmek için `-t SESSION` kullanın.

## Her iki bileşeni derleyin

Depoda tmux 3.8a'nın **sürüm kaynağı** ve o sürümün hazır derleme dosyaları bulunur. C derlemesi ayrı bir klasör kullanır ve hiçbir zaman arşiv indirmez. C çekirdeğinde ileride yapılacak değişiklikler `vendor/tmux` içinde yapılabilir; `make core` ile derlenir. KOVAN kendi `core/tmux` programını, Rust programına göre bulduğu yerden kullanır. Sistemde ayrıca tmux gerekmez. Var olan oturumlar için uyumlu bir tmux 3.8a sunucusu kullanın.

İlk satır, eksikse Rust bağımlılıklarını bir kez indirir. Altındaki her şey yalnızca yerel dosyaları kullanır:

```sh
cargo fetch --locked
make
make check
./target/release/kovan demo
```

Testler ayrıca Python 3, jq, Bash, Git, Clippy ve rustfmt ister. `make check`; biçim denetimini, uyarıları hata sayan Clippy'yi, Rust testlerini ve ayrılmış tmux senaryolarını çalıştırır. İsteğe bağlı `tests/compare.py`, örnek ekranlarda yeni başlatılan komutların süresini ölçer ve ayrıca Herdr CLI ister. Bu, canlı gecikme ya da doğruluk ölçümü değildir.

<!-- en: f7ae6d928e1b -->
