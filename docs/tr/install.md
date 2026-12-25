[KOVAN](../../README.tr.md) / [İlk oturum](getting-started.md) · [English](../install.md)

İlk kez mi kuruyorsunuz? [Sıfırdan kurulum](from-zero.md) sizi satır satır götürür. Bu sayfa bütün yolları ve ayrıntıları anlatır.

# KOVAN'ı kurun

tmux dışında, sıradan bir terminal kullanın. Tanıtımı denemek için bir model hesabı gerekmez.

| Elinizdeki | Nasıl kurulur | Gerekenler |
| --- | --- | --- |
| Ubuntu ya da macOS'ta kaynak kopyası | `bash Install.command` | Rust ve derleme araçları |
| macOS'ta kaynak kopyası, [iTerm2 önizlemesiyle](iterm2.md#tek-komutla-kurun) | `KOVAN_ITERM2=1 bash Install.command` | Ayrıca bir iTerm2 AutoLaunch kaydı ve Python bağımlılıkları kurar |
| Uygun bir hazır arşiv | Açın ve `bash Install.command` çalıştırın | Arşivin derlendiği sistemdeki çalışma kitaplıkları |
| Yerel bir Ubuntu paketi | `.deb` dosyasını APT ile kurun | Hedef bilgisayarda yönetici yetkisi |

Kaynaktan kurulum betiği bu depodadır. Aşağıdaki paket hedefleri yerel dosyalar üretir. İndirilebilir bir dosyaya güvenmeden önce [GitHub Releases](https://github.com/umitkacar/kovan-z/releases) sayfasında yayımlananlara bakın.

[Hazır paketlerin durumu](../distribution.md) · [Sağlık denetimi](cli.md#kurulum-denetimi)

## Bilgisayarı hazırlayın (bir kez)

**macOS** (Apple Silicon). `brew` yoksa önce [Homebrew](https://brew.sh)'u kurun; parolanızı sorar. Uyumlu bir Rust zaten kuruluysa `rust`'ı atlayın.

```sh
xcode-select --install
brew install rust pkgconf bison libevent
```

- `xcode-select --install`: komut satırı araçları için bir pencere açılır; kuruluysa atlayın

Bu paketler zaten kuruluysa `brew install` onları ve onlara bağlı her şeyi de günceller. Bunu istemiyorsanız ikinci satırı atlayın: kurulum betiği eksik olan aracın adını söyler, yalnız onu eklersiniz.

**Ubuntu 24.04.** Ubuntu'nun kendi Rust'ı 1.89'dan eskidir; güncelini [rustup](https://rustup.rs/) verir.

```sh
sudo apt update && sudo apt install git curl build-essential pkg-config bison libevent-dev libncurses-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

Sorduğunda Enter'a basın.

## Tek komutla kurun

Kurulum betiği [0.9.0-alpha.9 sürümünü, 802b4fec](https://github.com/umitkacar/kovan-z/commit/802b4fec48e156c25094ff74d7e460621f41ab31) indirir, arşivin SHA-256 değerini denetler ve `~/.local` altına kurar. Derleme araçları gerekir. Betik depodan indirilip çalıştırıldığı için isterseniz önce [kendisini](../../install.sh) okuyun. Kabuk ayarlarınızı değiştirmez ve ilgisiz bir kurulumun üstüne yazmaz.

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh | sh
```

Betik indirmeden önce araçları denetler, eksik olanın adını söyler. Kurduktan sonra programı `doctor --smoke` ile dener. Son satırı `Verified installation:` ve `kovan`'ın yoludur (kuruldu ve doğrulandı demektir). Yeni bir hesapta bu yol `~/.local/bin/kovan` olur. Varsayılan yerde daha önceki bir kurulum duruyorsa betik `~/.local/kovan-<sürüm>/bin/kovan` klasörünü seçer; eski komutunuz, izinleriniz ve kabuk ayarlarınız olduğu gibi kalır. Başka bir yer seçmek için borunun sağındaki `sh`'ye `KOVAN_PREFIX` verin. Sağlama değeri tutmazsa ya da açıkça verdiğiniz klasörde çakışan dosyalar varsa betik durur.

Sonra bu terminale `kovan`'ın yerini söyleyin ve deneyin:

```sh
export PATH="$HOME/.local/bin:$PATH"
kovan doctor
kovan demo
```

Her yeni terminalde geçerli olsun istiyorsanız aynı `export` satırını `~/.zshrc` (macOS) ya da `~/.bashrc` (Ubuntu) dosyasına ekleyin.

## Kaynak kopyasından kurun

Temiz bir klasörde:

```sh
git clone --depth 1 https://github.com/umitkacar/kovan-z.git
cd kovan-z
bash Install.command
"$HOME/.local/bin/kovan" demo
```

[Kurulum betiği](../../Install.command) paketteki tmux kaynağını denetler, kilitli Rust bağımlılıklarını indirir, ikisini birlikte derler ve `~/.local` altına kurar. Cargo ya da rustc bulunamazsa betik `$CARGO_HOME/bin` klasörüne (varsayılanı `~/.cargo/bin`) de bakar; bu yalnız kurulum süresince geçerlidir. macOS'ta kaynaktan derleme Homebrew'un durağan libevent arşivini kullanır; hazır paket çalışırken sistemin kitaplıklarını kullanır. Önbellek doluysa ağsız kurmak için: `CARGO_NET_OFFLINE=true bash Install.command`. Hiçbir kabuk dosyası değiştirilmez.

Başka bir sürümü bozmadan kurmak için yeni bir mutlak klasör verin, örneğin `bash Install.command "$HOME/.local/kovan-09"`. 0.9.0-alpha.10 kurulum betiği yarıda kalmış bir kopyalamayı sürdürebilir: aynı komutu yeniden çalıştırın. Hedefteki bir dosyanın bütün baytları oraya ait dosyanın başıyla aynıysa betik onu tamamlar; farklı her dosyayı, boş olanı da, geri çevirir. Hangi kopyayı çalıştırdığınızı `"$HOME/.local/kovan-09/bin/kovan" --version` gösterir.

## İmzayı denetleyin

Bir sürümün dosyalarının listesi `SHA256SUMS`, sahibinin bu listeye attığı imza `SHA256SUMS.sig` dosyasındadır. İkisi birlikte, dosyaların sahibinin yayımladıkları olduğunu gösterir. Anahtarı indirdiğiniz yerden değil, bu depodan alın. `ssh-keygen` macOS'ta hazır gelir; Ubuntu'da `openssh-client` paketiyle gelir.

<!-- release-key -->
Anahtarın parmak izi `SHA256:Dbc3BOto8JBui3lET8jj9AwXvwK+PLCUwjLO1ZLzh+o`. İndirdiğiniz dosyaların bulunduğu klasörde:

```sh
printf '%s\n' 'kovan-release namespaces="kovan-release" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHnFabB+ffgSQRfL9tstxwWZcJf+cxfQBt/PCAbAYR34' > kovan-signers
ssh-keygen -Y verify -f kovan-signers -I kovan-release -n kovan-release -s SHA256SUMS.sig < SHA256SUMS &&
  shasum -a 256 --ignore-missing -c SHA256SUMS
```

Beklenen: `Good "kovan-release" signature` ve indirdiğiniz her dosyanın arkasında `OK`. Başka bir şey görürseniz kurmayın. Listede kendi satırı olmayan dosya sürümün parçası değildir. Dosya adlarındaki sürüme de bakın: eski bir sürümün imzası da geçerlidir.
<!-- /release-key -->

Bir sürümün `install.sh` dosyası kurmadan önce aynı denetimi yapar. Kendine kefil olamaz; bu depodan almadıysanız önce onu burada denetleyin. [Kaynaktan kurulum betiği](../../install.sh) sabitlenmiş bir sürümden derler ve imzayı kullanmaz.

## Hazır bir arşivi kurun

İşletim sistemi, işlemci ve çalışma kitaplıkları uymalı. Mac paketi Apple Silicon içindir. 0.9.0-alpha.9'dan beri macOS 14 ya da daha yenisi için derlenir ve yalnız 26'da denendi; 0.9.0-alpha.8 macOS 26 ister. Arşivi ve ona ait SHA-256 dosyasını birlikte tutun; sağlama değerini güvendiğiniz bir kaynakla karşılaştırın. Sağlama değeri bozulmayı yakalar, yayımlayanı doğrulamaz.

```sh
name="kovan-0.9.0-alpha.10-$(uname -s)-$(uname -m)"
shasum -a 256 -c "$name.tar.gz.sha256" &&
  tar -xzf "$name.tar.gz" &&
  bash "$name/Install.command"
```

`~/.local` içinde başka bir KOVAN varsa olduğu gibi kalır, açık oturumları da sürer. Yenisi `~/.local/kovan-SÜRÜM` klasörüne kurulur; kurulumun son satırı onu adıyla söyler.

**Mac'te, tarayıcıyla indirdiyseniz,** macOS `tmux` ve `kovan` açılsın mı diye her biri için bir kez sorabilir. **Aç**'ı seçin. Kurulum bu yanıtı bekler. `curl` ile indirilen dosyada böyle bir işaret yoktur ve bir şey sorulmaz.

Linux'ta `sha256sum -c` de olur. Arşivin kurulum betiği kurmadan önce platformu ve dosyaların sağlama değerlerini denetler. Derleyici, Rust, Cargo ya da ağ gerekmez. Programlar sistemin kitaplıklarına dinamik olarak bağlanır. macOS'ta Apple Silicon arşivini kullanın. Ubuntu'da arşivin derlendiği sisteme uyan çalışma paketlerini kurun ya da bağımlılıkları kendiliğinden çözen Debian paketini kullanın. Kurmadan çalıştırmak için açılan klasörü bir arada tutun ve `"$name/release/kovan" demo` kullanın.

## Yerel bir Ubuntu paketini kurun

Ubuntu 24.04'teki amd64 alfa derlemesi için paket klasöründe şu komutları çalıştırın. Başka derlemelerde gerçek dosya adlarını kullanın.

```sh
file=kovan_0.9.0-alpha.10-1_amd64.deb
sha256sum -c "$file.sha256" &&
  sudo apt install "./$file"
/usr/bin/kovan --version
/usr/bin/kovan demo
```

APT `/usr/bin/kovan`, `/usr/lib/kovan/tmux` ve `/usr/share/doc/kovan` altındaki notları yönetir. PATH'te daha önce gelen bir kullanıcı kurulumu öne geçebilir; `command -v kovan` ile bakın. Paket sistemin `tmux` komutuna dokunmaz.

## Eski bir sürümden güncelleyin

Tek komut ve `Install.command`, duran bir programın yerine geçmez. Tek komut yeni sürümü eskisinin yanına kurar ve `kovan` sözü eskisini başlatmayı sürdürür. Yenisine geçmek için eski programı kenara, yenisini onun yerine koyun. Hiçbir şeyi kapatmanız gerekmez: ajanlar, kabuklar ve tmux sunucusu çalışmaya devam eder, `~/.local/state/kovan/` içindeki kayıtlarınız yerinde kalır.

1. [Tek komutu](#tek-komutla-kurun) çalıştırın. Son satırı yeni klasörü yazar: `~/.local/kovan-REVISION`. Onu buradaki ilk satıra yazın. Hiçbir şey taşınmadan önce iki dosya da kopyalanır; ad yanlışsa ya da disk doluysa eski sürüm olduğu gibi kalır; ikinci kez çalıştırmak bir şey değiştirmez:

   ```sh
   new="$HOME/.local/kovan-REVISION"
   old="$HOME/.local/kovan-before"
   bin="$HOME/.local/bin" lib="$HOME/.local/lib/kovan"
   "$new/bin/kovan" --version && ! cmp -s "$new/bin/kovan" "$bin/kovan" && mkdir -p "$old/bin" "$old/lib/kovan" &&
     cp "$new/bin/kovan" "$bin/kovan.new" && cp "$new/lib/kovan/tmux" "$lib/tmux.new" &&
     mv "$lib/tmux" "$old/lib/kovan/tmux" && mv "$lib/tmux.new" "$lib/tmux" &&
     mv "$bin/kovan" "$old/bin/kovan" && mv "$bin/kovan.new" "$bin/kovan"
   "$bin/kovan" --version
   ```

   Son satır yeni sürümü göstermelidir. Eski sürümü gösteriyorsa hiçbir şey değişmemiştir; nedeni üstündeki iletide yazar.

2. Açık duran bir kenar çubuğu ya da masa hâlâ eski programdır. Orada **q** tuşuna basıp yeniden açın; kenar çubuğu için `kovan open`.
3. Geri dönmek için `~/.local/kovan-before/bin/kovan` programını başlatın ya da iki dosyasını aynı yolla geri taşıyın. Bu klasörde tek sürüm durur: en son kenara koyduğunuz. Onu artık istemiyorsanız `~/.local/kovan-before/` ve `~/.local/kovan-REVISION/` klasörlerini silin.

`machine-operator.toml` ve `activity.toml` dosyaları `~/.local/lib/kovan/` içindedir. Yerlerinde kalırlar ve onları yalnız `~/.local` içindeki program okur. Ubuntu paketi kullanıyorsanız bunun yerine yeni `.deb` dosyasını eskisinin üstüne kurun.

### Ubuntu paketi ile kendi kopyanız yan yanaysa

Tek komut, paketin kurulu olup olmadığına bakmaz. Bilgisayarda ikisi de varsa `kovan`, PATH'te önce geleni başlatır; Ubuntu'da bu `~/.local/bin` klasörüdür. O zaman paketi güncellemek sizin gördüğünüz sürümü değiştirmez. Hangileri var, bakın:

```sh
type -a kovan
/usr/bin/kovan --version
```

- `type -a kovan`: ilk satır, başlayan programdır

İkisi de aynı oturumlarla ve aynı kayıtlarla çalışır; oturum açıkken geçiş yapabilirsiniz. Paketi kullanmak için kendi kopyanızı kenara koyun:

```sh
old="$HOME/.local/kovan-before"
mkdir -p "$old/bin" "$old/lib/kovan" &&
  mv "$HOME/.local/bin/kovan" "$old/bin/kovan" &&
  mv "$HOME/.local/lib/kovan/tmux" "$old/lib/kovan/tmux"
hash -r
kovan --version
```

- `hash -r`: açık duran terminal hâlâ eski yere bakar

Paket, `~/.local/lib/kovan/` içindeki `machine-operator.toml` ve `activity.toml` dosyalarını okumaz. Kendi kopyanızı kullanmak isterseniz `sudo apt remove kovan` çalıştırın.

## KOVAN'ı kaldırın

KOVAN'ın arka planda çalışan bir servisi yoktur ve kabuk ayarlarınıza dokunmaz. Kaldırmak, oturumlarını kapatıp dosyalarını silmek demektir.

1. **İşinizi bitirin.** Bir oturumu kapatmak içindeki ajanları ve kabukları da kapatır. `kovan start` ve `kovan demo` kendi tmux sunucularını kullanır: `kovan` ve `kovan-demo`. Neyin açık olduğuna bakın:

   ```sh
   core="$HOME/.local/lib/kovan/tmux"
   "$core" -L kovan list-sessions
   "$core" -L kovan-demo list-sessions
   ```

   Ubuntu paketinde ilk satır `core=/usr/lib/kovan/tmux` olur.

   `error connecting to` ya da `no server running on`, orada açık bir şey olmadığını gösterir. **Ctrl-b d** ile ayrıldığınız bir tanıtım hâlâ açıktır.

   Sonraki satırlar `kovan` ve `kovan-demo` adlı sunuculardaki bütün oturumları kapatır; bu bilgisayardaki başka bir KOVAN'ın oturumlarını da. Önce `list-sessions` çıktısına bakın. Sonra listelenenleri kapatın:

   ```sh
   "$core" -L kovan kill-server
   "$core" -L kovan-demo kill-server
   ```

   Bunu 2. adımdan önce yapın, çünkü 2. adım bu komutun programını siler. Kendi tmux'unuzla açtığınız oturumlar etkilenmez; oradaki bir KOVAN kenar çubuğunu **q** ile kapatın.

2. **Programı silin.** Varsayılan klasör için bütün dosyaları bunlardır. Başka bir klasör kullandıysanız `~/.local` yerine onu yazın.

   | Yol | İçindekiler |
   | --- | --- |
   | `~/.local/bin/kovan` | İstemci |
   | `~/.local/lib/kovan/` | tmux çekirdeği; oluşturduysanız `machine-operator.toml` ya da `activity.toml` |
   | `~/.local/share/doc/kovan/` | Lisanslar ve notlar |

   Kaynaktan kurulum betiği var olan bir kopyayı korur ve `~/.local/kovan-SÜRÜM/` klasörünü eklemiş olabilir; o klasör eksiksiz bir kurulumdur. Ubuntu paketi için bunun yerine `sudo apt remove kovan` çalıştırın. macOS'ta iTerm2 önizlemesini kurduysanız önce onun [kaldırma komutunu](iterm2.md) çalıştırın; AutoLaunch kaydını o kaldırır.

3. **Kayıtlarınıza karar verin.** `~/.local/state/kovan/` (ya da `$XDG_STATE_HOME/kovan/`) devir notlarını, Flow kayıtlarını ve klasör yollarıyla pencere adlarını içeren kayıtlı çalışma alanı düzenlerini tutar. Bir güncelleme bunlara ihtiyaç duyar. Klasörü yalnız artık istemiyorsanız silin.

4. **Artakalanları temizleyin.** Kurulum betikleri indirdiklerini geçici klasörünüzde `kovan-install.*` ya da `kovan-source.*` adlı bir klasörde bırakır. `~/.cache/kovan/` yalnız boş kilit klasörleri tutar.

## Paketleri derleyin ve doğrulayın

Hedef işletim sisteminde ve işlemcide çalıştırın. Kaynak gereksinimlerine Python 3.9+ ve jq'yu ekleyin. Ubuntu'da `make check-deb` ayrıca `dpkg-dev`, `binutils` ve GNU temel araçlarını ister. Çapraz derleme ayarları olmayan temiz bir kopya kullanın.

```sh
cargo fetch --locked
make check-package
make check-deb
```

- `make check-package`: hazır arşivi derler ve dener
- `make check-deb`: yalnızca Ubuntu'da; Debian paketini de derler ve dener

Yalnız paketlemek için `make package` ya da `make deb` kullanın. `target/dist/` içindeki her çıktının ayrı bir SHA-256 dosyası vardır. Paketlere derlemenin değil commit'in zamanı yazılır; bu yüzden aynı programlardan yapılan ikinci paket bayt bayt aynı dosyadır (başka bir zaman için `SOURCE_DATE_EPOCH` verin). [Paket oluşturucu](../../scripts/package.py) Rust programını, tmux çekirdeğini, notları ve bağımlılık lisanslarını içerir. [Paket testleri](../../tests/package.sh) atılabilir bir tmux sunucusu kullanır ve geçici bir ev klasörüne kurar. Debian doğrulaması dosyaları açar, sistemin paket veritabanına dokunmaz.

Hazır paket testleri Ubuntu 24.04 x86-64 ve macOS 26.6.2 arm64 üzerinde yapıldı. Mac testi salt okunur bir DMG kurulumunu da içeriyordu. 0.9.0-alpha.8'in Mac paketi Developer ID ile imzalıdır ve Apple tarafından onaylanmıştır (notarized). Geliştirici araçları olmayan ayrı bir Mac, 26'dan eski bir macOS ve Intel Mac henüz denenmedi. Bkz. [dağıtım ve sağlık denetimleri](../distribution.md).
