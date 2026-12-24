# Devir

**İş bir panelden ötekine bir notla geçer ve ancak biri kabul edince geçerli olur.** O ana kadar öteki panelde hiçbir şey değişmez.

## Deneyin

İki panel; `%0` bir görevi olan, `%2` görevi olmayan:

```sh
kovan -L kovan -t main task %0 "Bayrakları denetle"
kovan -L kovan -t main handoff %0 %2 --note "Testlerin yarısı yeşil" --stage verify
```

`h` ile başlayan bir numara yazar. Öteki panel için kabul edin:

```sh
kovan -L kovan -t main accept h1797375551939000001
```

Artık görevin başlığı [panoda](board.md) `%2` panelindedir. `kovan history` neyin nereye gittiğini listeler; sunucu kapandıktan sonra da.

## Bir devrin yolu

```text
pending ──accept──→ accepted ──restore──→ yeni bir kayıt, restored
   ├─────cancel──→ cancelled
   └──72 saat────→ süresi doldu: görünür, yalnızca iptal edilebilir
```

- **Aşama** ne istendiğini söyler: `discover` (araştır), `build` (yap), `verify` (doğrula) ya da `decide` (karar ver).
- **Aynı anda bir tane.** Öteki panelin görevi ve başka açık devri olmamalıdır.
- **Kabul anında yeniden denetlenir.** O panelin penceresi, programı ya da sunucusu baştaki değilse `accept` reddeder.
- **Süre.** 72 saatten eski açık bir devir artık kabul edilemez; yenisini hemen gönderebilirsiniz. `KOVAN_HANDOFF_EXPIRE_HOURS` bunu değiştirir; 1 ile 8760 arasında.

## Neyi yapmaz?

- **Ajana bir şey söylemez.** Panele gidin ve ne yapacağını siz yazın. KOVAN'ın hiçbir komutu oraya yazmaz.
- **Bir şey silmez.** İlk panel başlığını siz kaldırana kadar korur: `kovan task --clear %0`.
- **Başlığı aktarır, konuşmayı aktarmaz.** `restore` bitmiş bir başlığı boş bir panele kopyalar, o kadar.
- **Kabul edildi, bitti demek değildir.** İşin doğru olup olmadığını ancak [inceleme](review.md) gösterir.

## Devir mi, transfer mi, Flow mu?

| İstediğiniz | Komut |
| --- | --- |
| görevi yandaki panele vermek | `kovan handoff` |
| başka bir bilgisayara vermek | `kovan transfer`; bkz. [Makineler](machines.md) |
| çok ajana çok görev vermek, soruları ve sonuçları geri almak | [Flow](flow.md) |

Kayıtlar bilgisayarınızda tek, özel bir dosyadadır. [Nerede durduğu ve içinde ne olduğu (İngilizce)](../../json-api.md)

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Taşıdığı: [Görev panosu](board.md). Her panele bir başlık ve bir sütun; ajanın şu anda ne yaptığından ayrı.
- Bunu gösteren: [Sizi bekleyenler](attention.md). Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut.

| | |
| --- | --- |
| **Komutlar** | [`kovan handoff`](../../cli.md#handoff) · [`kovan accept`](../../cli.md#accept) · [`kovan cancel`](../../cli.md#cancel) · [`kovan restore`](../../cli.md#restore) · [`kovan history`](../../cli.md#history) · [`kovan transfer`](../../cli.md#transfer) |
| **Ayarlar** | [`KOVAN_HANDOFF_EXPIRE_HOURS`](../../settings.md) |
| **Daha derine** | [Workflows](../../workflows.md) (İngilizce) · [İlk oturum](../getting-started.md) |
| **Kodda** | [`src/mux/journal.rs`](../../../src/mux/journal.rs) |
| **Kanıtlayan testler** | [`workflow.sh`](../../../tests/workflow.sh) · [`handoff_expiry.rs`](../../../tests/handoff_expiry.rs) |

[KOVAN haritası](README.md)

<!-- end -->
