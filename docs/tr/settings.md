[English](../settings.md)

# Ayarlar

KOVAN'ın size ait tek bir küçük dosyası vardır; orada [neler yapabileceği](#kovan-neler-yapabilir) yazar. Geri kalan her şey için aşağıdaki değişkenleri bir komut başlarken okur, kendi işaretlerini de tmux'ta tutar. [Belge haritası](wiki/README.md) bu sayfanın İngilizcesindeki adları programla karşılaştırır: orada eksik bir ayar testi düşürür. Ayarların açıklamalarını ise programı yazanlar okuyup denetledi.

## Her gün için

| Değişken | Değerler | Neyi değiştirir? |
| --- | --- | --- |
| `KOVAN_LANGUAGE` | `en`, `tr` | Ekranların dilini. Yazmazsanız `LC_ALL`, `LC_MESSAGES` ve `LANG` içinden ilk dolu olan belirler: Türkçeyi gösteriyorsa Türkçe, değilse İngilizce. JSON iki dilde de aynıdır |
| `KOVAN_CHECKPOINTS` | `off` | Bununla açılan kenar çubuğu [düzeni kendiliğinden kaydetmez](wiki/checkpoint.md). Elle kaydetme yine çalışır |
| `KOVAN_HANDOFF_EXPIRE_HOURS` | `1` ile `8760` arası, yoksa 72 | Açık bir [devir](wiki/handoff.md) bu kadar saat sonra kabul edilemez. Geçmişte kalır |
| `NO_COLOR` | boş olmayan herhangi bir değer | Bütün ekranları renksiz yapar |

## KOVAN neler yapabilir?

`kovan settings` iki anahtarı, `worktrees` ve `links`, ve her birine kimin karar verdiğini gösterir. İkisi de `forbidden` (yasak) ile başlar; bu sürüm henüz ikisini de yapmaz. `~/.config/kovan/settings.toml` dosyasında dururlar. Dosyanın nasıl okunduğunu ve bilgisayarın sahibinin bunları nasıl kilitlediğini [komutun sayfası](cli.md#ayarlar) anlatır.

| Değişken | Değerler | Neyi değiştirir? |
| --- | --- | --- |
| `KOVAN_WORKTREES`, `KOVAN_LINKS` | `forbidden` | Bu değişkenle çalışan her şey için yasaklar. Hiçbir zaman izin veremez: başka her söz de yasaklar ve `kovan settings` bunu söyler |

## Masa ve başka bilgisayarlar için

| Değişken | Değerler | Neyi değiştirir? |
| --- | --- | --- |
| `KOVAN_DESK_TITLE` | en çok 40 karakterlik metin | Bir [masanın](desk.md) pencere başlığının ilk bölümünü; penceresini başlığından arayan bir başlatıcı için |
| `KOVAN_SSH_CONFIG` | tam yol | [Makineler dosyasındaki](machines.md) bilgisayarlar için KOVAN'ın `ssh -F` ile verdiği SSH ayar dosyasını. `kovan remote` bunu okumaz. Başkasının gönderdiği bir dosyayı asla kullanmayın. Bulunduğunuz klasördeki ya da deponun içindeki dosyayı KOVAN kabul etmez. Ev klasörünüz bir depoysa bu kural, doğrudan orada dururken de geçerlidir |
| `KOVAN_ACTIVITY_FILE` | tam yol | Bir programınızın [arka plandaki işleri](cli.md#etkinlik-dosyası) bildirdiği dosyayı. Bu dosya verilince her sunucu yönetilen sayılır: `kovan desk --interactive` reddedilir ve dosyada adı geçmeyen, boşta duran bir ajan BELİRSİZ görünür. [Daha fazlası](troubleshooting.md) |
| `KOVAN_ASK_BY_PROGRAM` | herhangi bir değer | KOVAN bir tmux sunucusuna sorularını soketinden kendisi sorar. Bu verilirse her soru için bir tmux istemcisi başlatır; 0.9.0-alpha.10'dan önceki sürümler böyle yapardı. Karşılaştırmak için, ya da KOVAN ile çekirdeği arasında başka bir şey durduğunda |

## Dosyalar nereye yazılır?

| Değişken | Verilmezse | Orada ne durur? |
| --- | --- | --- |
| `XDG_STATE_HOME` | `~/.local/state` | `kovan/`: devir defteri, kayıt noktaları, Flow'un adımları ve üstlenmeleri, açık görünümlerin listesi. Tam yol olmalıdır, değilse yok sayılır |
| `XDG_RUNTIME_DIR` | `~/.cache` | `kovan/`: iki başlatma birbirine girmesin diye kilit yerine geçen boş klasörler. Tam yol olmalıdır, değilse yok sayılır |
| `TMUX_TMPDIR` | `/tmp` | tmux'un bir ayarı: soketlerinin klasörü, `tmux-UID/AD`. KOVAN, `-L AD` ile verilen [sunucuyu](wiki/server.md) orada arar |

## Kurarken ya da derlerken

| Değişken | Kim okur? | Neyi değiştirir? |
| --- | --- | --- |
| `KOVAN_PREFIX` | kurulum betikleri | KOVAN'ın [kurulacağı](install.md) yeri. Tam yol olmalıdır; verilmezse `~/.local` |
| `KOVAN_ARCHIVE_DIR` | bir sürümün kurulum betiği | İnternetsiz bir bilgisayar için, indirilmiş dosyaların durduğu klasörü |
| `KOVAN_BUILD_REVISION`, `KOVAN_BUILD_ID` | derleyici | `kovan --version` çıktısında numaradan sonra yazanı |

## Programın yanındaki dosyalar

`lib/kovan` içindeki üç dosya gündelik kullanım için değil, kurulumun sahibi içindir ve başlangıçta hiçbiri yoktur: `activity.toml` ([arka plandaki işler](cli.md#etkinlik-dosyası)), `operator.toml` ([yönetilen tek bir sunucu için klavye](../desk.md#local-operator-keyboard)) ve `machine-operator.toml` ([aynısı, iki bilgisayar arasında](../machines.md#an-operator-desk-across-two-hosts)).

## Panel seçenekleri

KOVAN'ın tmux'ta tuttuğu işaretlerdir. Birine bakmak için: `tmux -L kovan show-options -p -t %0`.

**Sizin yazabilecekleriniz**, örneğin ajanı başlatan kendi betiğinizden:

| Seçenek | Ne söyler? |
| --- | --- |
| `@kovan-agent` | Burada hangi ajan çalışıyor: `claude`, `codex` ve benzerleri. KOVAN'ın kendi gördüğünün önüne geçer; `kovan launch` da bunu yazar |
| `@kovan-name` | Listelerin bu panel için gösterdiği ad |
| `@kovan-window-sidebar` | Bir oturum için: `off` ise yeni pencere kendiliğinden kenar çubuğu almaz. `tmux -L kovan set-option -t SESSION @kovan-window-sidebar off`. Oturum, onu oluşturan KOVAN'ı hatırlar: güncellemeden sonra o klasör gitmişse, oturum yeniden oluşturulana kadar yeni pencereler kenar çubuksuz açılır |
| `@kovan-sidebar-width` | Oturumun kenar çubuğu genişliğini sütun cinsinden ayarlayın. Örneğin `tmux -L kovan set-option -t OTURUM @kovan-sidebar-width 30`. 12 ile 65535 arasında bir tam sayı kullanın. Değer yoksa veya geçersizse üst sınır 26 sütundur. Kenar çubuğu yer elverdiğinde pencerenin en çok %40’ını kaplar. KOVAN bu ayarı açılışta ve standart iki panelli pencereyi yeniden boyutlandırırken uygular. Sıfırlamak için `tmux -L kovan set-option -u -t OTURUM @kovan-sidebar-width` komutunu çalıştırın |

**KOVAN'ın yazdıkları.** İsterseniz okuyun; değiştirmek için elle yazmayın, yanındaki komutu kullanın:

| Seçenek | Ne tutar? | Komut |
| --- | --- | --- |
| `@kovan-task`, `@kovan-lane` | [Panodaki](wiki/board.md) başlık ve sütun | `kovan task`, `kovan lane` |
| `@kovan-report`, `@kovan-report-owner` | Bir programın bildirdiği durum ve o programın adı | `kovan report` |
| `@kovan-hook`, `@kovan-timeline` | [Ajanın kendi kancalarının](live-events.md) söyledikleri | `kovan hook` |
| `@kovan-sidebar`, `@kovan-session` | Bu panel bir kenar çubuğudur; bu oturum KOVAN'ındır | `kovan open`, `kovan start` |
| `@kovan-unsaved` | Bu oturumun düzeni neden kaydedilmiyor | `kovan checkpoints` |
| `@kovan-sample`, `@kovan-ending` | Örneğin bir paneli; kapanmakta olan bir örnek | `kovan demo` |
| `@kovan-title` | Bir masanın pencere başlığı, masanın kendi sunucusunda | `kovan desk` |

<!-- en: 17162465ef01 -->
