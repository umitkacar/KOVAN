# Kenar çubuğu

**Pencerenin solunda dar bir liste: oturumun her paneli, [durumu](agent-state.md) ve oraya götüren tek tuş.** Kendisi de sıradan bir paneldir; tmux'un çalıştığı her yerde çalışır.

## Deneyin

`kovan start` ile açılan oturumda zaten vardır. Kendi tmux'unuzda:

```sh
kovan open
```

| Tuş | Kenar çubuğunda |
| --- | --- |
| **Tab** | geldiğiniz terminale döner |
| **↑ ↓**, **Enter** | bir panel seçer, oraya gider |
| **/** | arar |
| **n** | yalnızca sizi bekleyenleri gösterir |
| **?** | bütün tuşlar |
| **q** ya da **Esc** | yalnızca kenar çubuğunu kapatır. Arama açıksa Esc önce aramayı bitirir |

Kenar çubuğu olmadan `kovan next`, önce sizi bekleyen sonraki panele, yoksa bitmiş olana gider.

## Bir satır ne söyler?

Panelin adını ve durumunu, tek sözcük ve bir renkle. **OKUNMADI** (dar bir kenar çubuğunda **YENİ**), siz başka yerdeyken biten işi gösterir. Ajanların üstünde oturumun pencereleri vardır; tıklayınca oraya gidersiniz. [Düzen kaydedilemiyorsa](checkpoint.md) bunu son satır söyler.

## Adlar

KOVAN ajanı çalışan programdan tanır. Başka bir program onu gizliyorsa siz söyleyin:

```sh
tmux set-option -p @kovan-agent codex
tmux set-option -p @kovan-name reviewer
```

`kovan start` ile açılan bir oturumda `tmux`, `server exited unexpectedly` diyebilir: sisteminizin tmux'u orada daha eskidir, örneğin Ubuntu 24.04'te. Yerine `~/.local/lib/kovan/tmux` yazın. [Oturum ve hedef hataları](../troubleshooting.md#oturum-ve-hedef-hataları)

## Neyi yapmaz?

- **Hiçbir panele yazmaz.** Tıklama ya da Enter odağı taşır, o kadar.
- **Kendiliğinden geri gelmez.** Kapattıysanız kapalıdır. `kovan open` geri getirir.
- **Tek oturumu gösterir.** Bütün sunucu için [masa](desk.md), birden çok bilgisayar için [makineler](machines.md).
- **Odak değişince başkaları da görür,** aynı oturuma bakıyorlarsa: tmux'ta etkin pencere herkes için birdir.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Üzerinde çalıştığı: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- Gösterdiği: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Gösterdiği: [Görev panosu](board.md). Her panele bir başlık ve bir sütun; ajanın şu anda ne yaptığından ayrı.
- Götürdüğü: [Sizi bekleyenler](attention.md). Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut.

| | |
| --- | --- |
| **Komutlar** | [`kovan open`](../cli.md#open) · [`kovan next`](../cli.md#next) · [`kovan list`](../cli.md#list) |
| **Ayarlar** | [`NO_COLOR`](../settings.md) |
| **Panel seçenekleri** | [`@kovan-sidebar`](../settings.md#panel-seçenekleri) · [`@kovan-name`](../settings.md#panel-seçenekleri) · [`@kovan-window-sidebar`](../settings.md#panel-seçenekleri) |
| **Daha derine** | [Terminal rehberi](../terminal-guide.md) · [Klavye](../keyboard.md) |
| **Kodda** | [`src/sidebar.rs`](../../../src/sidebar.rs) · [`src/rail.rs`](../../../src/rail.rs) · [`src/watch.rs`](../../../src/watch.rs) · [`src/zoom.rs`](../../../src/zoom.rs) |
| **Kanıtlayan testler** | [`experience.py`](../../../tests/experience.py) · [`sidebar_hint.rs`](../../../tests/sidebar_hint.rs) · [`sidebar_race.sh`](../../../tests/sidebar_race.sh) · [`window_sidebar.sh`](../../../tests/window_sidebar.sh) |

[KOVAN haritası](README.md)

<!-- end -->
