# Masa

**Solda bir sunucunun bütün ajanları, sağda tek canlı terminal.** Birinden ötekine geçersiniz; bunun için hiçbir panel yerinden oynamaz.

```text
┌─────────────────────────────┬──────────────────────────┐
│ ⬢ KOVAN   4 panel           │                          │
│▌▶ tasarım   ● SİZİ BEKLİYOR │  seçilen panel, canlı    │
│   belgeler  ●         BİTTİ │                          │
│   testler   ●     ÇALIŞIYOR │                          │
└─────────────────────────────┴──────────────────────────┘
```

## Deneyin

tmux dışındaki bir terminalden:

```sh
kovan -L kovan desk
kovan -L kovan desk --interactive
```

İlki yalnızca izler. İkincisinde sağda terminal vardır ve her zamanki gibi yazarsınız. En az 60 sütun ister.

| Tuş | Ne yapar? |
| --- | --- |
| **F9** | listeye geçer |
| **F10** | terminale geçer |
| **/** | arar |
| **Enter** | seçilen paneli sağda gösterir |
| listede **n**, `--interactive` ile | seçilen panelin yanında Claude Code ya da Codex başlatır |
| listede **q** | masayı kapatır. Ajanlar çalışmayı sürdürür |

## Kenar çubuğu mu, masa mı?

[Kenar çubuğu](sidebar.md) tek bir oturumun içindedir; orada çalışan kişi içindir. Masa bütün oturumların yanında durur; onlara göz kulak olan kişi içindir. `--machines` ile [birden çok bilgisayarın](machines.md) yanında durur.

## Neyi yapmaz?

- **İzlerken yazmaz ve başkalarının odağını değiştirmez.** `--interactive` ile panel değiştirmek, o oturumun etkin penceresini, oraya bakan herkes için değiştirir.
- **Tuşlarınız kendiliğinden başka bir panele gitmez.** Sağdaki terminal kapanırsa masa da kapanır ya da seçiminizi bekler.
- **Bir sunucu için tek masa.** İkincisi, birincinin açık olduğunu söyler.
- **Saklanmaz.** Masa bir görünümdür. Kalıcı olan, arkasındaki sunucudur.

Gruplar, başlıklar ve operatör yetkileri [uzun sayfada (İngilizce)](../../desk.md); kısa Türkçesi [Masa](../desk.md).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Gösterdiği: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Açtığı: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- Okuduğu: [Anlık görüntü](snapshot.md). Bir sunucunun bütün panelleri tek okumada, JSON olarak: kim, durumu, nedeni ve okunduğu an.
- Bunun parçası: [Makineler](machines.md). SSH ile başka bilgisayarlardaki ajanlar; yalnızca adını verdiğiniz bilgisayarlarda.

| | |
| --- | --- |
| **Komutlar** | [`kovan desk`](../../cli.md#desk) |
| **Ayarlar** | [`KOVAN_DESK_TITLE`](../../settings.md) |
| **Panel seçenekleri** | [`@kovan-title`](../../settings.md#pane-options) |
| **Daha derine** | [Masa](../desk.md) |
| **Kodda** | [`src/mux/home/desk.rs`](../../../src/mux/home/desk.rs) · [`src/mux/paint.rs`](../../../src/mux/paint.rs) · [`src/mux/past.rs`](../../../src/mux/past.rs) · [`src/mux/typed.rs`](../../../src/mux/typed.rs) |
| **Kanıtlayan testler** | [`desk.sh`](../../../tests/desk.sh) · [`desk_title.rs`](../../../tests/desk_title.rs) · [`own-window.sh`](../../../tests/own-window.sh) · [`readonly.sh`](../../../tests/readonly.sh) · [`slow_terminal.py`](../../../tests/slow_terminal.py) · [`still_server.rs`](../../../tests/still_server.rs) · [`suspended_view.py`](../../../tests/suspended_view.py) · [`way_out.py`](../../../tests/way_out.py) |

[KOVAN haritası](README.md)

<!-- end -->
