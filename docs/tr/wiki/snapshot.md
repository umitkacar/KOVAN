# Anlık görüntü

**Bütün bir sunucunun tek okuması, JSON olarak: kim nerede, hangi durumda, neden ve bu bilgi ne kadar eski.** Ajanları başka yerde gösteren her şey, örneğin telefon uygulaması, buradan başlar.

## Deneyin

```sh
kovan -L kovan snapshot
kovan -L kovan snapshot --names
```

İlkinde ad ve metin yoktur. Linux'ta yine de bu bilgisayarı temsil eden bir numara vardır; iki görüntünün aynı yerden geldiği anlaşılabilir. İkincisi oturum, pencere ve panel adlarını ekler.

Tek bir panelin metni de alınabilir:

```sh
kovan -L kovan -t main preview %0 --json --lines 80
```

Siz söylemezseniz 40 satır verir, en çok 500.

## Bir panelin adresi

`%0` yalnızca siz bakarken kesindir. Anlık görüntü bir `pin` verir: sunucu, başlangıcı, oturum, pencere, panel ve işlem. Biri değişmişse bu adres artık kimseye uymaz ve onu taşıyan komut reddeder. Böylece hiçbir şey, yerine taşınan komşuya gitmez.

## Snapshot mı, list mi, inbox mu?

| İstediğiniz | Komut |
| --- | --- |
| bir program için sunucunun bütün panelleri | `kovan snapshot` |
| bir oturumun panelleri, görevleriyle | `kovan list` |
| yalnızca bir insana ihtiyacı olanlar | `kovan inbox`; bkz. [Sizi bekleyenler](attention.md) |

## Neyi yapmaz?

- **Bir andır, akış değildir.** Yeniden bilmek istediğinizde yeniden okuyun.
- **Asla içermez:** görev başlığı, ekrandan bir satır, komut ya da bildirim. `preview` içerir; ona terminalin kendisi gibi davranın.
- **Yazma hakkı vermez.** Adres kim olduğunu söyler, izniniz olduğunu değil.
- **tmux'un bitirmediği bir yanıtı vermez.** KOVAN yeniden sorar; yanıtsız kalırsa bunu söyler.

Bütün alanlar [JSON sayfasında](../json-api.md#snapshot).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Okuduğu: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Okuduğu: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- Bunu okuyan: [Ajanın sorusu](question.md). Sizi bekleyen ajanın sorusu, kelimesi kelimesine ve seçenekleriyle. KOVAN onu asla yanıtlamaz.
- Bunu okuyan: [Masa](desk.md). Solda bütün ajanlar, sağda tek canlı terminal; hiçbir panel yerinden oynamaz.

| | |
| --- | --- |
| **Komutlar** | [`kovan snapshot`](../cli.md#snapshot) · [`kovan preview`](../cli.md#preview) |
| **Daha derine** | [Otomasyon için JSON arayüzleri](../json-api.md) |
| **Kodda** | [`src/mux/snapshot.rs`](../../../src/mux/snapshot.rs) · [`src/mux/snapshot/follow.rs`](../../../src/mux/snapshot/follow.rs) · [`src/mux/snapshot/views.rs`](../../../src/mux/snapshot/views.rs) · [`src/mux/screens.rs`](../../../src/mux/screens.rs) · [`src/mux/cache.rs`](../../../src/mux/cache.rs) · [`src/mux/whole.rs`](../../../src/mux/whole.rs) · [`src/mux/preview.rs`](../../../src/mux/preview.rs) |
| **Kanıtlayan testler** | [`snapshot.sh`](../../../tests/snapshot.sh) · [`follow.sh`](../../../tests/follow.sh) · [`snapshot_operator.sh`](../../../tests/snapshot_operator.sh) · [`views.sh`](../../../tests/views.sh) · [`screens.sh`](../../../tests/screens.sh) · [`cut_answers.sh`](../../../tests/cut_answers.sh) · [`printed.sh`](../../../tests/printed.sh) |

[KOVAN haritası](README.md)

<!-- end -->
