# İnceleme

**Bir ajanın neyi değiştirdiğini herkesten önce siz okuyun.** Terminalde, tarayıcı olmadan; hiçbir şey yanlışlıkla dışarı çıkmaz.

## Deneyin

```sh
kovan review
kovan review --staged
kovan review --pr 17
```

İlki değişip henüz commit için hazırlanmamış olanları, ikincisi hazırlananları, üçüncüsü GitHub'daki bir pull request'i gösterir; bunun için sizin `gh` programınızı kullanır. Çıktı başka bir komuta aktarılırsa düz metin yazar.

## Daldan pull request'e

```sh
kovan review --open
```

1. Dal (branch) zaten GitHub'da olmalıdır. KOVAN hiçbir şey göndermez.
2. GitHub'ın kendi farkını okursunuz.
3. Dışarı çıkacak her şey ekrandadır: nereye gideceği, kimin okuyabileceği, başlık, metin, dosyalar.
4. `evet` yazarsınız (`yes` de olur). Başka hiçbir yanıt bir şey açmaz.

## Yorumlar ajana geri döner

Pull request açan bir ajan, yorumları kendisi bekleyebilir:

```sh
kovan review --pr 17 --comments --wait
```

Yeni bir şey yazılınca ya da istek birleştirilince veya kapatılınca biter. KOVAN 45 saniyede bir bakar. Beklemeyi yalnızca depoya yazma yetkisi olanlar sona erdirir; herkes için `--everybody` ekleyin. Bir saat sonra vazgeçer; süreyi `--timeout-ms` değiştirir.

## Neyi yapmaz?

- **Birleştirmez, onaylamaz.** Bunlar GitHub'da ve sizde kalır.
- **Kilit değildir.** `gh` programı olan bir ajan, bu yol olmadan da istek açabilir.
- **Git'in henüz izlemediği (untracked) dosyaları göstermez.** Onları `git status` listeler.
- **Alt modülün (submodule) içine bakmaz.** Onun için kayıtlı commit'i gösterir. İçindeki değişiklikler için `kovan review` komutunu alt modülün içinde çalıştırın.
- **Yorum sizin sözünüz değildir.** Dışarıdan gelen her satır `| ` ile başlar; böylece ajan onu sizin talimatınız sanmaz.

`kovan browse`, terminalin yanında bir sayfa açar; yalnızca Linux'ta. Tuşlar ve işaretler [terminal rehberinde (İngilizce)](../../terminal-guide.md#review-code-and-pull-requests).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Beklediği: [Sizi bekleyenler](attention.md). Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut.
- Buna götüren: [Flow (iş akışı)](flow.md). Çok ajan için görev kuyruğu: verildi, görüldü, kabul edildi, başladı, soruldu, teslim edildi.

| | |
| --- | --- |
| **Komutlar** | [`kovan review`](../../cli.md#review) · [`kovan browse`](../../cli.md#browse) |
| **Daha derine** | [Terminal guide](../../terminal-guide.md) (İngilizce) |
| **Kodda** | [`src/review.rs`](../../../src/review.rs) · [`src/review/open.rs`](../../../src/review/open.rs) · [`src/review/comments.rs`](../../../src/review/comments.rs) · [`src/review/github.rs`](../../../src/review/github.rs) · [`src/tools.rs`](../../../src/tools.rs) · [`src/account.rs`](../../../src/account.rs) · [`src/browser.py`](../../../src/browser.py) |
| **Kanıtlayan testler** | [`review.rs`](../../../tests/review.rs) · [`programs_outside.rs`](../../../tests/programs_outside.rs) · [`review_open.py`](../../../tests/review_open.py) |

[KOVAN haritası](README.md)

<!-- end -->
