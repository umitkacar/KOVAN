[KOVAN](../../README.md) / [Türkçe](README.md)

# İlk oturum

Bu sayfa sizi temiz bir kopyadan çalışan bir ajan masasına yaklaşık on dakikada götürür. İngilizce asıl sayfa: [Getting started](getting-started.md).

| Adım | Süre | Sonuç |
| --- | --- | --- |
| 1. Derle | 3–5 dk | `kovan` PATH üzerinde, paketlenmiş tmux çekirdeği yanında |
| 2. Demo | 1 dk | Durumlar, kenar çubuğu ve gelen kutusu |
| 3. İlk ajan paneli | 2 dk | Kenar çubuklu yönetilen bir oturumda gerçek bir ajan |
| 4. İlk devir | 2 dk | Önerilen, kabul edilen ve kaydedilen bir görev |
| 5. Masa | 1 dk | Tüm oturumlar tek rayda |

Derleme, demo ve devir adımları ajan hesabı, model API anahtarı ya da barındırılan bir servis gerektirmez; 3. adım yalnız kendi ajan CLI'nizi (ör. `claude`, `codex`) başlatır.

## 1. Derle

KOVAN iki çalıştırılabilir dosyayı birlikte taşır: Rust istemcisi `kovan` ve bu depodaki kaynaktan derlenen tmux 3.8a çekirdeği. İstemci PATH'teki başka bir tmux'u kullanmaz.

Gerekenler (Ubuntu): Rust 1.89+ ve Cargo, `build-essential`, `pkg-config`, `bison`, `libevent-dev`, `libncurses-dev`, `git`.

tmux dışındaki normal bir terminalde:

```sh
git clone https://github.com/umitkacar/kovan-z.git
cd kovan-z
cargo fetch --locked
make
export PATH="$PWD/target/release:$PATH"
kovan --version
```

- `cargo fetch --locked`: ağı kullanan tek adım
- `make`: önce target/core/tmux, sonra target/release/kovan

Bir öneke kurmak için `make install` (varsayılan `~/.local`) kullanın. Sorun olursa: [Troubleshooting](troubleshooting.md#derleme-ve-kurulum-sorunları).

## 2. Çevrimdışı demo

```sh
kovan demo
```

Üç örnek "ajan" `kovan-demo` adlı ayrı bir tmux sunucusunda açılır; hiçbiri bir modelle konuşmaz. Örnekte **Enter** durumu değiştirir; **Tab** kenar çubuğuna geçer, **/tests** ve **Enter** eşleşen örneğe odaklanır; kenar çubuğunda **Tab** önceki panele döner; örnekte **q** demoyu kapatır.

## 3. İlk ajan paneli

```sh
kovan start studio
```

`kovan` adlı kendi tmux sunucusunda, solda kenar çubuğu olan `studio` oturumu açılır. Kısa yol: terminalde `kovan` yazıp **N** tuşuna basın; ajanı, klasörü ve görevi sorar, başlatmadan önce önizleme gösterir. Ya da kabukta ajanınızı her zamanki gibi başlatın (`claude`, `codex`, ...). Birkaç saniye içinde satır **SHELL**'den ajanın durumuna (**BEKLEMEDE**, **ÇALIŞIYOR**) geçer. Bir sarmalayıcı yüzünden **SHELL** kalırsa paneli kendiniz etiketleyin:

```sh
tmux set-option -p @kovan-agent codex
tmux set-option -p @kovan-name reviewer
```

`kovan start` ile açılan bir oturumda `tmux`, `server exited unexpectedly` diyebilir: sisteminizin tmux'u orada daha eskidir, örneğin Ubuntu 24.04'te. Yerine `~/.local/lib/kovan/tmux` yazın. [Oturum ve hedef hataları](troubleshooting.md#oturum-ve-hedef-hataları)

## 4. İlk devir

Bir devir, bir panelin görevini başka bir panele önerir; hiçbir panele bir şey yazılmaz.

```sh
kovan task %1 "Fix checkout rounding"
kovan handoff %1 %2 --note "Compare the cart and receipt totals" --stage verify
kovan inbox
kovan accept KİMLİK
kovan board --print
```

- `kovan inbox`: devir kimliğiyle bekleyen satır

Kabul bir mesaj göndermez; hedef panele talimatı siz verirsiniz.

## 5. Tek ray

Oturumdan çıkın (**Ctrl-b d**) ve tmux dışındaki normal bir terminalde çalıştırın:

```sh
kovan -L kovan desk
kovan -L kovan desk --interactive
```

- `kovan -L kovan desk`: istemci eklemeden izle
- `kovan -L kovan desk --interactive`: kendi sunucunuz: sağda yazın

**F9** raya, **F10** terminale geçer; rayda **q** masayı kapatır, oturumlar çalışmaya devam eder. Ayrıntı: [Masa](desk.md), [Klavye](keyboard.md).
