# Canlı olaylar

**Claude Code ve Codex, başlarına geleni kendileri söyleyebilir.** Kancalarıyla KOVAN bir turun başladığı anı, bir sorunun açık olduğunu ve arkada iş sürdüğünü bilir. Kancalar yoksa ekranı okur; geri kalan her şey yine çalışır.

## Deneyin

KOVAN ajanlarınızın ayarlarını değiştirmez. Satırları yazar; siz okur ve eklersiniz:

```sh
kovan hook --print claude
kovan hook --print codex
```

Codex yeni bir kancayı ancak `/hooks` ile güvendiğinizi belirttikten sonra çalıştırır. Ardından bir ajanın başladığından beri ne yaptığı, en çok 256 durum değişikliği geriye kadar okunabilir:

```sh
kovan -L kovan timeline PIN
```

`PIN`, panelin tam adresidir. Her panel için `kovan -L kovan snapshot` verir.

Kancaların söylediğini yalnızca `kovan snapshot`, `kovan question` ve `kovan timeline` kullanır. Kenar çubuğu ve `kovan list` ekranı okumayı sürdürür.

## Ekran ve kanca birlikte

- Ekrandaki bir soru, sorusuz bir kaydın önüne geçer.
- Bir kanca paneli asla `idle` yapmaz. Bunu yalnızca ekran yapabilir.
- Eski kanıt eski kalır: zaman, baktığınız anın değil olayın zamanıdır.
- Bir işlem ötekilerden ayırt edilemiyorsa durum `unknown` olur ve nedenini söyler.

## Neyi söylemez?

- **İpucudur, kanıt değildir.** Ajanın çalıştırdığı her komut böyle bir kayıt yazabilir. Hiçbir birleştirme ve hiçbir onay yalnızca buna dayanmasın.
- **Bir izne verilen yanıtı kimse bildirmez.** İki programda da bunun için bir olay yoktur. Soru; aracı, turu ya da alt ajanı bitince veya sonraki istemle kapanır.
- **Çökme bir şey bildirmez.** O zaman işlemin kendisine bakılır.
- **Söz saklamaz.** Kayda zaman, tür ve sayı girer; istem ve komut girmez.

İki programın her olayı ve KOVAN'ın ondan ne anladığı [uzun sayfada (İngilizce)](../../live-events.md).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Daha kesin yaptığı: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.

| | |
| --- | --- |
| **Komutlar** | [`kovan hook`](../../cli.md#hook) · [`kovan timeline`](../../cli.md#timeline) |
| **Panel seçenekleri** | [`@kovan-hook`](../../settings.md#pane-options) · [`@kovan-timeline`](../../settings.md#pane-options) |
| **Daha derine** | [Live events of Claude Code and Codex](../../live-events.md) (İngilizce) |
| **Kodda** | [`src/mux/hook.rs`](../../../src/mux/hook.rs) · [`src/mux/timeline.rs`](../../../src/mux/timeline.rs) · [`src/observe/hook.rs`](../../../src/observe/hook.rs) · [`src/observe/history.rs`](../../../src/observe/history.rs) · [`src/observe/hook/orders.rs`](../../../src/observe/hook/orders.rs) |
| **Kanıtlayan testler** | [`hook.sh`](../../../tests/hook.sh) · [`timeline.sh`](../../../tests/timeline.sh) · [`timeline.rs`](../../../tests/timeline.rs) · [`same_folder.sh`](../../../tests/same_folder.sh) |

[KOVAN haritası](README.md)

<!-- end -->
