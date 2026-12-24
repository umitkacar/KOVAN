[KOVAN](../../README.tr.md) / [English](../from-zero.md)

# Sıfırdan kurulum

Mac ya da Ubuntu bir bilgisayarınız var ve daha önce hiç program derlemediniz. Yaklaşık on beş dakikada ilk ajanınız KOVAN'da çalışır. Her satırı terminale kopyalayın, Enter'a basın ve ekranda çıkanı buradakiyle karşılaştırın.

5. adımdaki ajanın kendisi dışında hiçbir şey hesap ya da anahtar istemez.

## Ajanınız kursun

Bilgisayarda Claude Code ya da Codex zaten var mı? Şunu yapıştırın:

```text
Bu bilgisayara benim için KOVAN'ı kur. Önce şu sayfayı oku ve
sistemime (macOS ya da Ubuntu) uyan adımları izle:
https://raw.githubusercontent.com/umitkacar/kovan-z/main/docs/tr/from-zero.md

- Her komutu, neyi değiştireceğiyle birlikte, çalıştırmadan önce
  bana göster.
- install.sh dosyasını çalıştırmadan önce oku ve ne yaptığını bana
  iki cümleyle anlat.
- Önce neyin kurulu olduğuna bak, yalnızca eksikleri kur.
- sudo isteyen her şeyi ve Homebrew kurulumunu ben çalıştırırım:
  komutu ver, sonra bekle.
- Var olan bir kovan'a dokunma, hiçbir tmux sunucusunu durdurma.
- PATH satırını yalnızca henüz yoksa ekle.
- Kendi kabuğunda kovan'ı, kurulumun "Verified installation"
  yanında yazdığı tam yolla çağır.
- Kurulumu kısa bir TMPDIR ile çalıştır: curl ... | TMPDIR=/tmp sh
- Hiçbir korumayı kapatma: izin kipi, güvenlik duvarı, anahtarlık,
  kurulumun denetimleri. Bir adım bunu gerektiriyor gibiyse dur ve
  bana söyle.
- Bir adım olmazsa dur ve bana mesajı göster.
- En sonda o yolla "doctor --smoke" çalıştır ve sonucu göster. İlk
  oturumumu nasıl açacağımı ve hepsini nasıl kaldıracağımı söyle.
```

Aşağıdakiler aynı adımların elle yapılanıdır.

## 1. Terminali açın

- **Mac:** <kbd>Command</kbd> + <kbd>Boşluk</kbd> tuşlarına basın, `Terminal` yazın, <kbd>Enter</kbd>'a basın.
- **Ubuntu:** <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>T</kbd> tuşlarına basın.

## 2. Araçları bir kez kurun

KOVAN sizin bilgisayarınızda derlenir. Bunun için birkaç araç gerekir.

**Mac.** Araçlar [Homebrew](https://brew.sh) ile gelir. Sizde olup olmadığını `brew --version` söyler. Yoksa [brew.sh](https://brew.sh) sayfasındaki satırı çalıştırın. Parolanızı ister, Apple'ın komut satırı araçlarını da kurar ve en sonda **Next steps** başlığı altında iki satır yazar: onları da çalıştırın. Sonra:

```sh
brew install rust pkgconf bison libevent
```

Homebrew bir süredir mi kurulu? O zaman `brew install` bu dördünden sizde olanları ve onlara bağlı her şeyi de günceller; bu uzun sürebilir ve başka programları değiştirebilir. Bunu istemiyorsanız yalnız `brew list --versions rust pkgconf bison libevent` çıktısında görünmeyenleri yazın.

**Ubuntu 24.04.** İlk satır parolanızı ister. İkincisi `Do you want to continue? [Y/n]` diye sorarsa <kbd>Enter</kbd>'a basın. Üçüncüsü [Rust kurulumudur](https://rustup.rs): sorduğunda yine <kbd>Enter</kbd>'a basın. Ubuntu'nun kendi Rust'ı bu iş için eskidir.

```sh
sudo apt update
sudo apt install curl git build-essential pkg-config bison libevent-dev libncurses-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## 3. KOVAN'ı kurun

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh | sh
```

İsterseniz önce [betiği okuyun](../../install.sh). Araçları denetler, kaynağın sabit bir halini alır, sağlama toplamını karşılaştırır, iki ile beş dakika arasında derler ve sonucu dener. En sonda şu yazar:

```text
Verified installation: /Users/siz/.local/bin/kovan
```

Ubuntu'da yol `/home/` ile başlar. Bir araç eksikse hangisi olduğunu söyler ve hiçbir şey kurmaz.

## 4. Terminale yerini söyleyin

Kurulum hiçbir ayarınızı değiştirmez; bu yüzden terminal komutu henüz tanımaz. Bir kez:

**Mac**

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

**Ubuntu**

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
```

**Verified installation** yanında başka bir yol mu yazıyor? O zaman `$HOME/.local/bin` yerine o klasörü yazın.

Terminali kapatıp yenisini açın. Şimdi:

```sh
kovan --version
kovan demo
```

İlk satır `kovan 0.9.0-alpha.7` yanıtını verir. İkincisi hesap ve internet istemeden üç terminalli bir örnek açar. Çıkmak için <kbd>Ctrl</kbd> + <kbd>b</kbd>, sonra <kbd>d</kbd>.

## 5. İlk ajanınız

Bir projenizin klasörüne gidip başlatın. Henüz yoksa ilk satır boş bir klasör açar:

```sh
mkdir -p ~/projem
cd ~/projem
kovan start
```

KOVAN, kenar çubuğuyla açılır. Büyük bölüme her zamanki gibi `claude` ya da `codex` yazın. Henüz yok mu? Nasıl kurulacağını [Claude Code](https://code.claude.com/docs/en/setup) ve [Codex](https://github.com/openai/codex) sayfaları anlatır.

Ajan kenar çubuğunda belirir: çalışıyor, bitti ya da sizi bekliyor.

- **Çalışır bırakıp çıkmak:** <kbd>Ctrl</kbd> + <kbd>b</kbd>, sonra <kbd>d</kbd>. Ajan çalışmayı sürdürür.
- **Geri dönmek:** yeniden `kovan start`.
- **Bir terminal daha:** <kbd>Ctrl</kbd> + <kbd>b</kbd>, sonra <kbd>c</kbd>.

## 6. Telefonunuzda

[Kovan-Z](https://github.com/umitkacar/kovan-z-app) aynı ajanları iPhone'da gösterir. Onun [başlangıç sayfası](https://github.com/umitkacar/kovan-z-app/blob/main/docs/tr/start.md) bu sayfanın bittiği yerden sürer.

## Kaldırmak isterseniz

Önce neyin kapatılacağını ve hangi dosyaların KOVAN'a ait olduğunu [kaldırma sayfası (İngilizce)](../install.md#remove-kovan) anlatır. Oradaki kapatma komutları `kovan` adlı sunucudaki bütün oturumları kapatır; bu bilgisayarda başka bir KOVAN varsa onunkileri de. Önce `list-sessions` çıktısına bakın. Sonra `~/.zshrc` dosyasını (Ubuntu'da `~/.bashrc`) açıp 4. adımdaki satırı çıkarın. Rust ve öteki araçlar kalabilir; KOVAN çalışmak için onlara ihtiyaç duymaz.

## Bir şey yolunda gitmezse

| Ekranda yazan | Yapılacak |
| --- | --- |
| `command not found: kovan` | 4. adım, sonra **yeni** bir terminal penceresi. |
| `command not found: brew` | Homebrew'un **Next steps** altındaki iki satırı eksik. Kurulumunu yeniden çalıştırın, en sonda yazar. |
| `Missing cargo` ya da başka bir araç | 2. adım, sonra yeniden 3. adım. |
| `Rust 1.89 or newer is required` | Mac: `brew upgrade rust`. Ubuntu: `rustup update`. |
| `Keeping the existing installation` | Sizde eski bir KOVAN vardı ve yerinde duruyor. Yenisi, en sonda yazan yoldadır. |

Geri kalan her şeye `kovan doctor` bakar. Dahası: [Sorun giderme (İngilizce)](../troubleshooting.md) · [Daha uzun ilk tur](getting-started.md) · [Öteki kurulum yolları (İngilizce)](../install.md)
