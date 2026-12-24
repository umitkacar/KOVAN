# Sizi bekleyenler

**Şu anda bana kimin ihtiyacı var?** Yanıtı size tek liste verir; bir betikte ise tek komut bunu bekler.

## Deneyin

```sh
kovan -L kovan inbox --all
```

Önce yanıt bekleyen paneller gelir, sonra kapananlar, sonra açık [devirler](handoff.md), en sonda da biten işler, başarısız turlar ve yazılıp gönderilmemiş metinler. Okumak bir şeyi değiştirmez, hiçbir şeyi görüldü saymaz.

Bir ajan sizi bekleyene ya da bitirene kadar beklemek için:

```sh
kovan -L kovan -t main wait %0 --until blocked,done --timeout-ms 600000
```

| Çıkış kodu | Ne oldu? |
| ---: | --- |
| `0` | Beklenen oldu; durum yazılır |
| `124` | Süre doldu. Son görülen yazılır |
| `1` | Panel yok ya da artık yerinde başkası var |

`--timeout-ms` yoksa 30 saniye bekler. Böylece bir betik, her dakika bakmadan "testler bitince haber ver" diyebilir.

## Birden çok bilgisayar, ağ olmadan

`kovan inbox --all --json` çıktısı bir dosyaya kaydedilebilir. `kovan fleet ofis=inbox.json`, her birinin önünde bir adla, bu dosyaları hiçbirine bağlı olmayan bir bilgisayarda bir araya getirir; metin olarak ya da tek bir HTML sayfasında.

## Neyi yapmaz?

- **Kimseye yanıt vermez.** Sizi oraya götürür, kararı siz verirsiniz.
- **İşin doğru olduğunu söylemez.** `done` ajanın kendi sözüdür.
- **Bir anı kaçırabilir.** `wait` saniyede on kez bakar. İki bakış arasında gelip geçen görülmez.
- **`unknown` evet demek değildir.** KOVAN bir paneli okuyamıyorsa beklemeyi sürdürür.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Beklediği: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Gösterdiği: [Devir](handoff.md). İş bir panelden ötekine bir notla geçer ve ancak kabul edilince geçerli olur.
- Buna götüren: [Kenar çubuğu](sidebar.md). Pencerenin solundaki liste: her ajan, durumu ve ona götüren tek tuş.
- Buna götüren: [Ajanın sorusu](question.md). Sizi bekleyen ajanın sorusu, kelimesi kelimesine ve seçenekleriyle. KOVAN onu asla yanıtlamaz.
- Bunu bekleyen: [İnceleme](review.md). Değişikliği terminalde okuyun, pull request'i açın, yorumları ajana ulaştırın.

| | |
| --- | --- |
| **Komutlar** | [`kovan inbox`](../../cli.md#inbox) · [`kovan wait`](../../cli.md#wait) · [`kovan fleet`](../../cli.md#fleet) |
| **Daha derine** | [Workflows](../../workflows.md) (İngilizce) · [JSON interfaces for automation](../../json-api.md) (İngilizce) |
| **Kodda** | [`src/mux/inbox.rs`](../../../src/mux/inbox.rs) · [`src/mux/wait.rs`](../../../src/mux/wait.rs) · [`src/mux/fleet.rs`](../../../src/mux/fleet.rs) |
| **Kanıtlayan testler** | [`fleet_inbox.rs`](../../../tests/fleet_inbox.rs) · [`workflow.sh`](../../../tests/workflow.sh) |

[KOVAN haritası](README.md)

<!-- end -->
