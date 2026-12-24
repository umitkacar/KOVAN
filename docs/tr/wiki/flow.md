# Flow (iş akışı)

**Çok görev, çok ajan ve her an sıranın kimde olduğu belli.** Flow, bilgisayarınızda bir kuyruktur. Görevi, boşta olan ve onu yapabilen bir panele verir ve her adımı saklar.

## Deneyin

İnceleme yapan bir panel ve ona bir görev:

```sh
kovan -L kovan flow studio enroll reader review %2
kovan -L kovan flow studio submit docs1 author review "Kurulum rehberini denetle"
kovan -L kovan flow studio desk
```

## Bir görevin yolu

```text
bekliyor → kaydedildi → görüldü → kabul edildi → sürüyor → sonuç → doğrulandı
                                                    ⇅
                                                   soru
```

`status`, kimin kimi beklediğini en eskiden başlayarak listeler:

```text
  WAITS FOR                 SINCE    TASK          TITLE
  a reviewer                14 min   docs1         Kurulum rehberini denetle
```

Bir teklif beş dakika yanıtsız kalırsa ya da çalışandan beş dakika ses çıkmazsa Flow bunu görevi verene not eder. Kimsenin elinden bir şey almaz.

## Kim denetler?

İşi yapan asla denetlemez. `verify` başka bir ajanın panelinde çalışır. `--subject` ile sonuç, sürümünü de söyler; örneğin bir commit numarası. Başka bir sürümün incelemesi reddedilir.

## Neyi yapmaz?

- **Model başlatmaz, hiçbir panele yazmaz.** Teklif bir nottur. Onu bir insanın ya da betiğinizin alması gerekir.
- **Söylenene inanır.** `started` ve `result`, onları yazanın sözüdür. Doğrulandı demek, bir başkası baktı demektir.
- **Arka planda çalışmaz.** Saate, biri sorduğunda ya da `kovan flow studio watch author 600` açıkken bakar.
- **Kendiliğinden yinelemez.** Başarısız bir görev, siz `retry` deyince yeniden denenir.
- **Tek kişi içindir.** Bütün ajanlar sizin hesabınızla çalışır; adları etikettir, kilit değildir.

Her adım komutuyla birlikte [uzun sayfada (İngilizce)](../../flow.md).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- İş verdiği: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Üzerinde çalıştığı: [Makineler](machines.md). SSH ile başka bilgisayarlardaki ajanlar; yalnızca adını verdiğiniz bilgisayarlarda.
- Götürdüğü: [İnceleme](review.md). Değişikliği terminalde okuyun, pull request'i açın, yorumları ajana ulaştırın.

| | |
| --- | --- |
| **Komutlar** | [`kovan flow`](../../cli.md#flow) |
| **Daha derine** | [Follow a task from request to review](../../flow.md) (İngilizce) |
| **Kodda** | [`src/mux/machines/flow.rs`](../../../src/mux/machines/flow.rs) · [`src/mux/machines/flow/claims.rs`](../../../src/mux/machines/flow/claims.rs) · [`src/mux/machines/flow/desk.rs`](../../../src/mux/machines/flow/desk.rs) |
| **Kanıtlayan testler** | [`flow.sh`](../../../tests/flow.sh) · [`flow_claims.sh`](../../../tests/flow_claims.sh) · [`flow_race.py`](../../../tests/flow_race.py) |

[KOVAN haritası](README.md)

<!-- end -->
