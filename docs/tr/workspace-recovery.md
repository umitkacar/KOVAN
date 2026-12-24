[KOVAN](../../README.tr.md) / [İş tarifleri](workflows.md) / [English](../workspace-recovery.md)

# Görev başlatma ve çalışma alanını kurtarma

## Görevi önce görün

Bunu tmux dışında, sıradan bir terminalde çalıştırın. İlk örnek yerel bir kabuk açar ve model kotanızdan harcamaz.

```sh
kovan launch shell "$PWD" "Kenar çubuğunu incele"
```

Programı, klasörü ve başlığı denetleyin. Başlatmak için bir kez **Enter**'a basın; vazgeçmek için **q** yazıp **Enter**'a basın. Kişisel `kovan` sunucusunda kenar çubuklu yeni bir oturum açılır. Kabuk örneği görevi yalnızca etiket olarak kullanır, metni asla çalıştırmaz. **Ctrl-b d** ile ayrılın. Gerçek bir ajan başlatmak için önce onun programını kurup oturum açın, sonra şu komutlardan birini seçin.

```sh
kovan launch codex "$PWD" "Başarısız testleri incele ve ilk hatayı açıkla"
kovan launch claude "$PWD" "Bu klasördeki değişiklikleri özetle"
```

Claude ve Codex görevi ilk istek olarak alır. Kotanızdan harcayabilir ve var olan izinleriyle işlem yapabilirler. Güvendiğiniz bir klasör ve program kullanın. Görev metni kabuk geçmişinde, süreç bilgilerinde ve tmux kayıtlarında görünebilir; gizli bilgi yazmayın. Sınır 120 yazdırılabilir karakterdir. Başta tire ve sonda noktalı virgül kabul edilmez.

Seçilen klasörde, onun içindeki ya da onu kapsayan bir klasörde, kişisel sunucuda çalışan bir Claude ya da Codex paneli varsa önizleme onu adıyla söyler ve uyarır: aynı klasördeki iki ajan birbirinin dosyalarının üzerine yazabilir. `kovan launch` ile başlatılan paneller `@kovan-agent` işaretini taşır; bu yüzden ajan hangi süreç adını gösterirse göstersin tanınırlar. Enter yine başlatır; q ve ardından Enter vazgeçer.

Ajan, adını verdiğiniz klasörde başlar ya da hiç başlamaz: klasörün adı ne olursa olsun, klasör tam o anda ortadan kalksa bile.

Oluşturma iletisi yeni bir panelin açıldığını doğrular. Oturum açma, güven ve izin soruları için terminale bakın. Panelin açılması, ajanın işe başladığını tek başına göstermez; bunu `--wait` gösterir. Oturuma bağlanılamazsa yeniden denemeden önce Home'a bakın. Komutu yeniden çalıştırmak ayrı bir oturum açar.

Görevi yazmayabilirsiniz. O zaman ajan açılır ve sizi bekler. `--session`, yeni oturuma harf, rakam, `-` ve `_` işaretlerinden 1 ile 48 karakter arasında bir ad verir; bu seçenek yoksa KOVAN adı sayılardan oluşturur. Bir oturumun taşıdığı ad reddedilir; ancak o oturumda yalnız KOVAN'ın kendi kenar çubuğu kaldıysa ad yeniden kullanılır. Program hemen biterse `--wait` onun panelini kaldırır; bu sırada o oturumda açtığınız bir pencere kalır.

```sh
kovan launch claude "$PWD" --session magaza
```

## Ajanın başlayıp başlamadığını bilin

```sh
kovan launch claude "$PWD" "Bu klasördeki değişiklikleri özetle" --wait
kovan launch claude "$PWD" "Bu klasördeki değişiklikleri özetle" --yes --wait --json
```

`--wait` yeni panele bakar, içine hiçbir şey yazmaz ve şu kodlardan biriyle biter. 60 saniye sonra vazgeçer; başka bir sınırı `--timeout-ms N` ile verin.

| Kod | Sonuç | Anlamı |
| ---: | --- | --- |
| 0 | `begun` | Ajan çalışırken görüldü ya da kendi [kancası](live-events.md) görevi aldığını kaydetti. `shell` için: kabuk çalışıyor |
| 3 | `needs_you` | Önce bir şey soruyor, örneğin klasöre güvenilip güvenilmeyeceğini. `--json` soruyu veri olarak içerir |
| 1 | `ended` | Program sona erdi. Son satırı gösterilir |
| 124 | `not_known` | Süre içinde bunların hiçbiri görülmedi. Ajan yine de başlayabilir: panele bakın |
| 4 | hiçbir şey başlatılmadı | Önizlemede vazgeçtiniz ya da `--yes`, aynı klasörde, içinde veya üstünde başka bir ajan buldu |

Boşta duran bir ajan başlamış sayılmaz, çünkü görevi okumadan önce de boşta durur. Görevi olmayan bir ajan ise boşta durduğunda başlamıştır. Bu yüzden çok hızlı bir ajan, kancası kurulu değilse `not_known` ile bitebilir.

`--yes`, betikler için önizlemenin sorusunu atlar. O zaman uyarısını kimse okumaz; bu nedenle klasördeki başka bir ajan başlatmayı durdurur. `--shared` buna rağmen başlatır. KOVAN, bir ajanın kendi sorularını atlamasını sağlayan bir seçeneği asla eklemez. `--json --started` ile, panel açılır açılmaz önce bir nesne daha gelir: `session`, `id`, `agent` ve `"outcome":"started"`. Böylece bir program, ajan açılırken terminali gösterebilir. Yalnız `--json` ile standart çıktıda tek bir nesne bulunur: `session`, `id`, `agent`, `task`, `state`, `outcome`, `question`, `last_line` ve `elapsed_ms`. Görev yoksa `task` değeri `null` olur. Önizleme standart hataya yazılır.

## Çalışma alanını kaydedin

Kişisel bir sunucuda düzeni, oturumu kaybetmeden **önce** kaydedin. Aşağıdaki örnek yeni bir oturum adı ve daha önce kullanılmamış bir kayıt adı kullanır.

```sh
kovan -L kovan start --detach studio
kovan -L kovan -t studio save-workspace before-review
```

KOVAN, `$XDG_STATE_HOME/kovan` altında, o yoksa `~/.local/state/kovan` altında size özel bir JSON dosyası saklar. İçinde klasör yolları, pencere adları ve sıraları, panel düzeni ve seçimi, kenar çubuğunun olup olmadığı, görev başlıkları ve elle seçilmiş sütunlar bulunur. Dosya düz metindir. Yanındaki ikinci küçük dosya `workspace-v1-NAME.agents`, hangi panellerde Claude Code ya da Codex çalıştığını ve aynı klasörde kendi türünden başka biri olup olmadığını söyler. Komut satırından, oturum numarasından ya da konuşmadan hiçbir şey içermez. Kaydetme, var olan bir kaydın üzerine yazmaz; düzeni değiştirdikten sonra yeni bir ad verin. Kendiliğinden yapılan bir kayıtta, hangi bilgisayarda ve o bilgisayarın hangi açılışında yapıldığı da iki özet değer olarak durur: [düzen, yalnızca sunucusunun sona erdiği bilinen yerde önerilir](#bir-çökmeden-sonra).

## Kendiliğinden kayıt

Kendiliğinden kaydı kapatmak için kenar çubuğunu açmadan önce `KOVAN_CHECKPOINTS=off` ayarlayın. Örneğin `KOVAN_CHECKPOINTS=off kovan -L kovan start --detach studio`. Zaten çalışan bir kenar çubuğu ilk ayarını korur. Onu kapatın ve kaydı kapalı olarak yeniden açmak için `KOVAN_CHECKPOINTS=off kovan -L kovan -t studio open` kullanın. Değişken olmadan yeni bir kenar çubuğu açmak, sunucu kapalı ayarla başlamış olsa bile kaydı yeniden açar. Elle `save-workspace` ve kurtarma yine çalışır. Bu ayar yalnızca kaydetmeyi yönetir; bu soketin kayıtlarının ne kadar saklandığını değiştirmez.

Bir oturumda kenar çubuğu varsa ilk kenar çubuğu (en küçük numaralı pencerede olanı) o oturumun kaydını aynı özel klasörde kendiliğinden tutar. En çok 30 saniyede bir bakar; düzen, bir klasör, görev başlığı ya da sütun değiştiyse dosyayı tek adımda değiştirir. Böylece kayıtlar başarılı oldukça bir sunucu çökmesi en çok son 30 saniyenin değişikliklerini kaybettirir. Kayıt, ajan listesinin yanında yürür; yoğun bir disk kenar çubuğunu bekletmez. Silinmiş bir klasör yoluyla birlikte kaydedilir; başlık ya da etiketteki satır sonu boşluğa dönüşür; kurtarmanın alamayacağı pencere adı ya da görev kısaltılır; KOVAN'ın tanımadığı sütun dışarıda bırakılır. Bunların hiçbiri ötekilerin kaydını durdurmaz. Hiç alınamayan bir kayıt (örneğin disk dolu, 64'ten çok pencere ya da yanıtı eksik gelecek kadar yoğun bir sunucu) 30 saniye sonra yeniden denenir; son sağlam kayıt kalır. O zaman oturumdaki her kenar çubuğunun son satırında **Kaydedilmiyor** yazar: henüz hiç kayıt yoksa hemen, varsa art arda ikinci başarısızlıktan sonra; bir kayıt bir dakika geri dönmezse de öyle. Adı değişen oturum yeni adındaki dosyaya geçer; eski adlı dosya, o adı sunucuda başka bir oturum almadıysa silinir. Oturumu yaşarken kaybolan kayıt dosyası bir sonraki bakışta yeniden yazılır.

Her tmux sunucusu kendi adıyla yazar: `auto-HASH-START-PID-SESSION` (HASH soket yolunu, START ve PID sunucuyu belirtir). Bu yüzden yeni bir sunucu, öncekinin kaydettiğinin üzerine asla yazmaz. `kovan start`, önceki sunucuları kayıt bırakmış bir sokette yeni bir sunucunun ilk oturumunu açarken önce tam o oturumun düzenini [önerir](#bir-çökmeden-sonra); ötekilerin her biri için komutu, yaşıyla birlikte standart hataya bir kez yazar: `--detach` ile hemen, değilse siz oturumdan ayrılınca, çünkü bağlı ekran onu örter:

```sh
kovan -S SOCKET recover-workspace auto-1a2b3c4d-1766000000-4242-main recovered
```

Başarılı bir kurtarma, kullandığı kendiliğinden kaydı kaldırır; bir klasör eksikse ya da bir panel hemen kapandıysa kaldırmaz. Yeni sunucunun bu ilk başlangıcı, soket başına en son üç sunucunun kayıtlarını ve bir haftadan yeni bütün kayıtları korur; daha eskiler ve bir saatten eski yarım dosyalar silinir. O sunucudaki sonraki bir `kovan start` hiçbir şey silmez. `auto-` ile başlayan adlar ayrılmıştır; `save-workspace` onları kabul etmez.

Elle alınan kaydın sınırları burada da geçerlidir.

Bir sunucunun tamamını, nedeniyle birlikte görmek için:

```sh
kovan -L kovan checkpoints
```

```text
studio: saved, last change written 12 min ago
review: NOT SAVED: more than 64 windows, last change written 3 h ago
notes: NOT SAVED: no sidebar is open in it
```

Saatler önceki bir kayıt hata değildir: dosya yalnızca bir şey değişince yazılır. Eski bir KOVAN'ın kenar çubuğu neden bildirmez; güncellemeden sonra onu kapatıp yeniden açın. `KOVAN_CHECKPOINTS=off` ile açılmış kenar çubuğu burada kapatılmış olarak görünür; kendi son satırı değişmez.

## Kendiliğinden kayıtlara bakın ve temizleyin

Temizliği yalnızca sunucuların çalıştığı yerde, aynı hesaptan, aynı bilgisayardan ve aynı PID alanından yapın. Bu klasörü bir kapsayıcı (container) ya da başka bir bilgisayar da kullanıyorsa oradaki çalışan sunucu burada durmuş görünebilir. Paylaşılan bir klasörde temizlik yapmayın.

Her komut, özel klasörü **bütün** yerel soketler için kullanır. Bir sunucunun başlaması bu genel taramayı asla başlatmaz. Özet; dosya sayısını, toplam boyutu ve en eski dosyanın yaşını saniye olarak gösterir. Yolları, oturum adlarını ve içerikleri göstermez.

```sh
kovan checkpoints
kovan checkpoints --clean
```

İlk komut, yarım yazımlar ve kayıtların yanındaki küçük dosyalar içinde olmak üzere kendiliğinden oluşan dosyaları sayar. İkincisi silinebilecek olanları önceden gösterir. Onları silmek için açıkça `kovan checkpoints --clean --apply` çalıştırın. Komut her seferinde yeniden denetler; bu yüzden sayı, önizlemeyle silme arasında değişebilir. Başlangıçtaki ayıklamadan farklı olarak bu temizlik, bir soketin son kayıtlı düzenini de silebilir. Önizleme, etkilenen soketleri kayıtlı özet değerlerine göre sayar. Yarım yazımlar kayıtlı düzen sayılmaz. Temizlik yarıda kalırsa hata iletisi kaç dosyanın silindiğini söyler.

Son değiştirilmelerine göre, tamamlanmış kayıtlar yedi günden, yarım dosyalar bir saatten eski olmalıdır. İkisi için de kayıtlı sunucunun gittiğine dair kanıt gerekir. Başka bir sürece verilmiş olsa bile kullanımda olan bir PID ya da kesin sonuç vermeyen bir süreç denetimi dosyayı korur. Kayıtlı sunucu başlangıcından önce değiştirilmiş dosya da korunur. Temizlik, tam olarak `auto-HASH-START-PID-SESSION` biçimindeki bir adı, eski bir sürümde elle seçilmiş olsa bile kendiliğinden sayar. Bkz. [kayıtların gizliliği (İngilizce)](../../SECURITY.md#checkpoint-privacy).

## Bir çökmeden sonra

Her zaman yazdığınızı yazın. Oturumun sunucusu gitmiş ve düzeni saklanmışsa `kovan start` hiçbir şey açmadan önce sorar:

```text
Son "main" artık çalışmıyor. Düzeni saklandı: 3 pencere, 7 panel, kayıt 2 dakika önce.
Sonraki değişiklikler içinde yok. Yalnız kabuklar açılır; hiçbir program ya da ajan başlatılmaz.

  Enter  geri getir
  n      boş başla
```

- **Enter** düzeni kendi adıyla yeniden kurar ve açar. Bir klasör gitmişse ya da orada bir ajan duruyorduysa KOVAN önce satırları gösterir ve bir Enter daha bekler, çünkü oturum ekranı örter. Orada Ctrl-C düzeni ayakta bırakır, açmaz.
- **n** eskisi gibi boş bir oturum açar. Saklanan düzen kalır; komutu, oturumdan ayrılınca yazılır.
- **Ctrl-C** hiçbir şey başlatmaz. Bir sonraki `kovan start` yeniden sorar.

Soru dururken açık oturum yoktur; bu yüzden kimse yanıtınızı beklemez ve Ctrl-C kimsenin işini bitirmez. Bu arada başka biri o adla bir oturum başlattıysa onunkine girersiniz ve hiçbir şey geri getirilmez.

KOVAN bir çökmeyi, sizin istediğiniz bir kapanıştan ayıramaz: son kabuğu kapatan kişiye de sorar. Yalnızca başlattığınız oturum için, yalnızca bu soketin son sunucusu için ve yalnızca o sunucunun sona erdiği kanıtlanmışsa sorar: süreci yoktur ya da bu bilgisayar o zamandan beri yeniden başlatılmıştır. Öteki bütün durumlarda sormaz, komutu eskisi gibi yazar: sürecin numarası kullanımdaysa, düzen ev klasörünüzü paylaşan başka bir bilgisayarda saklandıysa ya da onu eski bir KOVAN sakladıysa. Tek bir imajdan çoğaltılmış ve makine numarası aynı kalmış bilgisayarlar burada tek bilgisayar gibi görünür; her birine kendi numarasını verin. Çıktı bir boruya gidiyorsa ya da `--detach` kullanılıyorsa soru sorulmaz. Bir adım başarısız olursa ad boş kalır, saklanan düzen olduğu gibi durur ve o ana kadar kurulan kısım `recovered-NUMBER` adlı bir oturumda bulunur.

### Aynı soru, bir program için

`kovan start` yerine kendi yazdığınız bir pencere de sorabilir. Bu komut sunucu başlatmaz, hiçbir şeyi silmez ve klasörlerin hiçbirine bakmaz:

```sh
kovan -L kovan kept --json
```

```json
{"format":1,"socket":"/tmp/tmux-1000/kovan","running":false,"sessions":[
  {"checkpoint":"auto-1a2b3c4d-1766000000-4242-main","name":"main","windows":3,"panes":7,"age_s":120,"last":true,
   "agents":[{"window":"0:api","folder":"/home/you/work/api","agent":"claude"}],"why":null}]}
```

Bu soketin daha önceki sunucularından kalan ve kimsenin geri getirmediği her oturumu söyler; aynı adlı oturumlardan yalnızca sonuncusunu. `last`, son sunucudan kalanlarda `true` olur. Şu anda çalışan bir sunucunun (`running`) kendi sakladıkları listede yer almaz. Düzen geri getirilebiliyorsa `why` değeri `null` olur. Getirilemiyorsa nedenini söyler: `running` (o sunucunun numarası kullanımda), `elsewhere` (başka bir bilgisayarda saklanmış), `unknown` (daha eski bir KOVAN saklamış) ya da `unreadable` (okunamıyor). Dosyanın yalnızca kısaltılmış adı kaldıysa `name` değeri `null` olur. Ad, tmux'un bir adda kabul ettiği her işaretle, olduğu gibi verilir; çünkü sonraki komut onu böyle ister. Ekrana yazmadan önce temizleyin. Pencere ve klasör adları temizlenmiştir. Kişi evet derse:

```sh
kovan -L kovan recover-workspace auto-1a2b3c4d-1766000000-4242-main main --json
```

Düzen, yukarıdaki **Enter** gibi, ancak kurulup ayakta durunca adını alır. Yanıtta her panel için bir öğe vardır: `kovan snapshot` çıktısındaki `pin`, düzendeki penceresi ve yeri, kendi klasöründe durup durmadığı (`folder_gone`) ve ajanını geri getiren satır. `"done":false` ise o adda bir oturum zaten açıktır: ona dokunulmaz ve hiçbir şey kurulmaz. Bir hata, yanıt yerine bir ileti ve 0 dışında bir çıkış kodu verir.

## Sunucuyu kaybettikten sonra kurtarma

Elle ya da başka bir adla:

```sh
kovan -L kovan recover-workspace before-review recovered
kovan -L kovan -t recovered list
kovan -L kovan start recovered
```

Kurtarma önce bağlı olmayan bir oturum oluşturur. Yeni bir oturum adı seçin ve aynı hesabı kullanın. Klasörü gitmiş ya da içine giremediğiniz bir panel, üstünde hâlâ duran en yakın klasörde açılır; klasörünün adı `;` ile biten ya da satır sonu, sekme veya başka bir denetim karakteri taşıyan panel de öyle. Kurtarma bunların her birini adıyla söyler ve kaydı korur. Gerekiyorsa klasörleri yerine koyup başka bir adla yeniden kurtarın. Başka haklarla çalışan bir program, örneğin bir root kabuğu, klasörünü göstermez: KOVAN o panelin başladığı klasörü kaydeder. Kurtarma her panelde, `kovan start` gibi, kendi kabuğunuzu yeni olarak açar. Kabuğunuzun başlangıç dosyaları klasörü değiştiriyorsa bu burada da geçerlidir. Kabuğu bitiriyorlarsa paneli kapanır: kurtarma iki saniye sonra panelleri sayar, biri eksikse hatayla biter ve kaydı korur. [Ajanları](#bir-ajanı-geri-getirin) kendiniz yeniden açın. Çalışan süreçler, düzenleyicide kaydedilmemiş yazı, model konuşmaları ve ekran geçmişi bu dosyadan kurtarılamaz. Farklı boyutta bir terminalle bağlanmak düzeni yeniden boyutlandırabilir. Kurtarma yarıda kalırsa başka bir ad denemeden önce adı geçen oturuma bakın.

### Bir ajanı geri getirin

Kurtarma hiçbir ajanı başlatmaz ve hiçbir şey yazmaz. İçinde bir ajan çalışmış panelleri, her biri için o panelde yazacağınız satırla birlikte sayar:

```text
Agents that sat here. None was started. To get one back, type its line in its pane:
  %3  0:api  /home/you/work/api
      claude --continue    the last conversation in this folder
  %6  1:infra  /home/you/work/infra
      codex resume --last  the last conversation in this folder
```

İki program da konuşmalarını klasöre göre saklar ve iki satır da klasörün **son** konuşmasını açar; kayıttan sonra başka bir yerde yaptığınızı da. Aynı klasörde bir türden birden çok ajan durduysa, bu oturumda ya da sunucunun başka bir oturumunda, satır onun yerine programın kendi listesini açar; böylece iki panel aynı konuşmayı sürdürmez. Gitmiş bir klasör için satır verilmez. Ajan şimdiki ayarlarınız ve izinlerinizle sürer ve kotanızdan harcayabilir.

Bu bilgiler kaydın yanındaki küçük dosyadan gelir. Dosya yoksa ya da başka bir kayda aitse kurtarma eskisi gibi çalışır ve kimseyi saymaz. Eski bir KOVAN bu dosyayı yok sayar ve bir kaydı silerken geride bırakır; bu sürümün `kovan checkpoints --clean` komutu onu bulur.

Kayıt biçimi, KOVAN'la gelen tmux 3.8a düzenine göredir. En çok 64 pencere, pencere başına 32 çalışma paneli ve isteğe bağlı tek bir sol kenar çubuğu kullanın. Dosya sınırı 4 MiB'dir. Testler yan yana dizilmiş panelleri kapsar. Yüzen paneller ve bağlı pencereler için tam aynılık sözü verilmez.

Tek bir devir için `kovan restore ID %PANEL` kullanın. Ayrı ortamda yapılan kabul denemeleri için [çalışma alanı testine](../../tests/workspace.sh) ve [başlatma testine](../../tests/launch.sh) bakın.

<!-- en: 9f5e160423bf -->
