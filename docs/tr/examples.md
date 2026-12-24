[KOVAN](../../README.tr.md) / [İlk oturum](getting-started.md) / [Klavye](keyboard.md) / [English](../examples.md)

# KOVAN'ı denemenin üç yolu

**31 saniyelik [videoyla](../media/kovan-tour.mp4) başlayın** ya da deponun bir kopyasında [etkileşimli gezintiyi](../index.html#film) açın. Kayıttaki üç panel de KOVAN'ın kendi çevrimdışı örneğinden gelir. Hiçbirinde model hesabı, gerçek müşteri oturumu ya da uzak bir bilgisayar yoktur.

[Türkçe altyazı](../media/kovan-tr.vtt) · [Hareketli önizleme](../media/sidebar.gif)

## Gezintiyi çevrimdışı izleyin

Oynatıcıyı, iki altyazıyı, görev canlandırmasını ve üç karşılaştırma görünümünü tek dosyada tutmak için deponun bir kopyasında, Python 3.10 ya da sonrasıyla şunu çalıştırın:

```sh
python3 scripts/build-tour.py
```

Oluşan `target/KOVAN-Desktop-Tour.html` dosyasını tarayıcıda açın. Dosya internetsiz çalışır; uzun rehberlerin bağlantıları, siz seçerseniz GitHub'ı açar. Betik yalnızca Python'un standart kitaplığını kullanır ve var olan dosyanın üzerine yazmaz. Yenisini oluşturmadan önce eskisini saklamak istiyorsanız adını değiştirin.

## 1. Bekleyen soruyu yakalayın

[Programı derledikten](getting-started.md#1-derle) sonra sıradan bir terminalde `kovan demo` yazın. Yeni bir örnekle başlayın. Bu örnekten daha önce ayrıldıysanız başka bir adımda açılabilir.

| Süre | Yapın | Neye bakmalı? |
| --- | --- | --- |
| 00:00 | Sol sütuna bakın | Örnekte üç pencere ve tek bir durum listesi var. |
| 00:03 | Tasarım panelini okuyun | Örnek Claude oturumu, etiket seçimi için sizi bekliyor. |
| 00:07 | Örnekte **Enter**'a basın | Örnek "çalışıyor" durumuna geçer. Gerçek bir ajanın panelinde Enter o ajana gider. |
| 00:10 | **Tab**'a basın, sonra `/api` yazın | Kenar çubuğunda yalnızca eşleşen test paneli kalır. |
| 00:14 | Bir kez **Enter**'a basın | Odak test paneline geçer. |
| 00:18 | Örnekte **Enter**'a basın | Örnek 12 testin geçtiğini söyler. Bu sayı örnek senaryonun parçasıdır. |
| 00:22 | Görev panosuna ikinci bir terminalde bakın | Panoda süren bir iş ve biten iki iş görünür. |
| 00:27 | Örneğe dönüp **q**'ya basın | Örnek kapanır. Kenar çubuğundaki **q** ise yalnızca kenar çubuğunu kapatır. |

Videoda Linux için 0.9.0-alpha.2 örneğinden seçilmiş terminal kareleri kullanıldı. Vurgular, süreler ve kapanıştaki pano çizimi sonradan eklendi. Pano, kısa bir görev başlığı yazıldıktan sonra komutun verdiği gerçek çıktıyı gösterir. Video sessizdir; altyazıyı oynatıcıdan Türkçe ya da İngilizce seçebilirsiniz.

## 2. Aynı çalışma alanını başka bir kabuktan okuyun

Örneği açık bırakın. PATH'inde `kovan` ve `jq` bulunan ikinci bir kabukta şunları çalıştırın. Bu komutlar yalnızca bilgi okur, odağı değiştirmez.

```sh
kovan -L kovan-demo -t demo list |
  jq -r '.[] | [.id, .name, .state] | @tsv'
kovan -L kovan-demo -t demo inbox --json |
  jq '{complete, items: [.items[] | {id, state}]}'
kovan -L kovan-demo -t demo board --print
```

Bir sonucu beklerken gerçek kimliği kullanın. Test panelini, numarasını elle yazmadan beklemek için:

```sh
pane=$(kovan -L kovan-demo -t demo list |
  jq -er '.[] | select(.name == "api-tests") | .id')
kovan -L kovan-demo -t demo wait "$pane" --until done,blocked --timeout-ms 15000 --json
```

Durum tutarsa komut 0 ile, süre dolarsa 124 ile biter. Örnek hâlâ çalışıyorsa bekleme sürerken paneline dönüp **Enter**'a basın. Başka bir şey yapmadan önce JSON'a bakın. Terminaldeki durum tek başına işin doğru yapıldığını göstermez.

## 3. Gerçek bir devri izleyin

`make` bittikten sonra deponun kopyasında [örnek betiği](../../examples/first-tour.sh) çalıştırın. Bash ve jq gerekir. Betik kendi özel örneğini başlatır, panel kimliklerini kendisi bulur ve ayrı bir kayıt defteri kullanır; bu yüzden birinci örneğin yanında çalışabilir.

```sh
bash examples/first-tour.sh
```

Betik, kenar çubuğundaki etiketlerin denetlenmesini ister ve şu geçişleri sınar:

1. Alıcının gelen kutusunda bekleyen bir kayıt var.
2. Bilgisayarın başındaki kişi başlığı kabul ediyor. Betik bu adımı, sonra atılacak oturumda kendisi yapar.
3. Alıcı panel yeni başlığı gösteriyor, gönderen kendi kopyasını koruyor. İki terminale de model komutu yazılmıyor.

Betik biterken özel örnek oturumunu kapatır; küçük geçici klasörünü ise inceleyebilmeniz için bırakır ve yolunu yazar. Kabul edilen başlık yalnızca bir devirdir. Asıl işi izlemek için [altı adımlık canlandırmaya](../index.html#journey) bakın, sonra kimin iş alabileceği, işin başladığının kaydı, sorular ve inceleme için [Flow rehberini](flow.md) okuyun.

## Çalışma alanını işinize göre seçin

[Karşılaştırma sayfasını](../compare.html) açıp **Remote work** (uzaktan çalışma) ya da **Team review** (ekip incelemesi) seçeneğini işaretleyin. Sizin için önemli olmayan maddelerin işaretini kaldırın; puan ve toplam birlikte değişir. Hangi özelliğin ek yazılım istediğini ve nelerin gerçek bilgisayarlarda denendiğini [kanıt rehberi (İngilizce)](../competition.md) anlatır.

<!-- en: be98f388be3e -->
