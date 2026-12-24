# Görev panosu

**Her panel ne için orada?** [Durum](agent-state.md), ajanın şu anda ne yaptığını söyler. Görev ise neden orada olduğunu söyler ve ajan dinlenirken de kalır.

## Deneyin

```sh
kovan -L kovan -t main task %0 "Kurulum rehberini denetle"
kovan -L kovan -t main board
kovan -L kovan -t main board --print
```

İlki panele 1 ile 120 karakter arasında, sonunda `;` olmayan bir başlık verir. İkincisi panoyu açar, üçüncüsü yazdırır.

| Tuş | Panoda |
| --- | --- |
| oklar | bir kart seçer |
| **Enter** | kartın paneline gider |
| **1**–**4** | kartı elle bir sütuna koyar |
| **0** | kartı yeniden kendi hâline bırakır |

## Dört sütun

Kendi hâlindeki kart, ajanını izler:

| Ajan | Sütun |
| --- | --- |
| çalışıyor | `doing` (yapılıyor) |
| sizi bekliyor ya da kapandı | `review` (inceleme) |
| bitti | `done` (bitti) |
| geri kalan her şey | `todo` (yapılacak) |

Elle siz karar verirsiniz: `kovan -L kovan -t main lane %0 review`. Siz `auto` diyene kadar orada kalır.

## Neyi yapmaz?

- **Ajana bir şey söylemez.** Başlık insanlar içindir. Ajanın ne yapacağını kendi terminaline yazarsınız.
- **Bütün işlerin listesi değildir.** Kart için bir panel gerekir. Ajan bekleyen görevler için [Flow](flow.md) vardır.
- **Geçmiş değildir.** Panel gidince kartı da gider. [Kayıt noktası](checkpoint.md) başlığı ve sütunu saklar; [devir](handoff.md) kimin kime verdiğini saklar.
- **`done` sütununda olması,** işin doğru olduğunu söylemez.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Okuduğu: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Bunu gösteren: [Kenar çubuğu](sidebar.md). Pencerenin solundaki liste: her ajan, durumu ve ona götüren tek tuş.
- Bunu taşıyan: [Devir](handoff.md). İş bir panelden ötekine bir notla geçer ve ancak kabul edilince geçerli olur.
- Bunu saklayan: [Kayıt noktası ve kurtarma](checkpoint.md). Kendiliğinden kaydedilen düzen; sunucu kaybolunca geri gelir. Yalnızca kabuklar.

| | |
| --- | --- |
| **Komutlar** | [`kovan board`](../../cli.md#board) · [`kovan task`](../../cli.md#task) · [`kovan lane`](../../cli.md#lane) |
| **Panel seçenekleri** | [`@kovan-task`](../../settings.md#pane-options) · [`@kovan-lane`](../../settings.md#pane-options) |
| **Daha derine** | [Workflows](../../workflows.md) (İngilizce) |
| **Kodda** | [`src/board.rs`](../../../src/board.rs) · [`src/mux/tasks.rs`](../../../src/mux/tasks.rs) |
| **Kanıtlayan testler** | [`workflow.sh`](../../../tests/workflow.sh) |

[KOVAN haritası](README.md)

<!-- end -->
