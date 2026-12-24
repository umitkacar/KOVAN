# Makineler

**Birden çok bilgisayardaki ajanlar tek listede, zaten kullandığınız SSH üzerinden.** Hesap yok, arada sunucu yok. Masa ve liste yalnızca dosyanızda yazan bilgisayarlarla konuşur.

## Deneyin

`machines.toml` dosyasını yazın:

```toml
[[machine]]
name = "burasi"

[[machine]]
name = "ofis"
ssh = "ben@ofis"
input = true
```

```sh
kovan machines machines.toml
kovan desk --machines machines.toml
```

İlki kimlerin olduğunu yazar. İkincisi hepsi için tek [masadır](desk.md). Bir dosyada 1 ile 16 arasında bilgisayar olur. Her birinde KOVAN kurulu olmalı ve SSH parola sormadan bağlanabilmelidir.

## İzlemek ve yazmak

- Her bilgisayar yalnızca izlenir. `input = true` orada yazmanıza izin verir, yalnızca orada.
- Bir bilgisayar yanıt vermezse satırı durur ve bunu söyler. Ötekiler sürer.
- Bağlantı koparsa yeniden siz seçersiniz. Tuşlarınız asla sıradaki bilgisayara gönderilmez.

## Yalnızca bir anlığına

`kovan remote ofis`, `ssh` gibi, oradaki KOVAN'ı bu terminalde açar. `kovan remote --print ofis` önce komutu gösterir.

Oradaki bir ajana görev vermek için: `kovan transfer`, bilgisayarlar arasında bir [devirdir](handoff.md).

## Neyi yapmaz?

- **Kendiliğinden kimseyi bulmaz.** Masa dosyadaki bilgisayarları, `kovan remote` ise sizin yazdığınızı bilir.
- **Kapı (port) açmaz.** Kullandığı sizin SSH'nizdir; anahtarlar ve kurallar sizindir.
- **Ad kanıt değildir.** Bir bilgisayarın kim olduğunu SSH'nin sunucu anahtarı söyler. O denetimi kapatmayın.
- **Uyuyan bir bilgisayarı uyandırmaz.** Yanıt vermeyen, yanıt vermiyor diye gösterilir.

Daha fazlası: [Makineler, uzun sayfa](../machines.md) ve [bir ağ nasıl denenir (İngilizce)](../../network-test.md).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Parçası olduğu: [Masa](desk.md). Solda bütün ajanlar, sağda tek canlı terminal; hiçbir panel yerinden oynamaz.
- Okuduğu: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Bunun üzerinde çalışan: [Flow (iş akışı)](flow.md). Çok ajan için görev kuyruğu: verildi, görüldü, kabul edildi, başladı, soruldu, teslim edildi.

| | |
| --- | --- |
| **Komutlar** | [`kovan machines`](../../cli.md#machines) · [`kovan roster`](../../cli.md#roster) · [`kovan remote`](../../cli.md#remote) |
| **Ayarlar** | [`KOVAN_SSH_CONFIG`](../../settings.md) |
| **Daha derine** | [Makineler (SSH)](../machines.md) · [Three-endpoint network test](../../network-test.md) (İngilizce) |
| **Kodda** | [`src/mux/machines.rs`](../../../src/mux/machines.rs) · [`src/mux/machines/desk.rs`](../../../src/mux/machines/desk.rs) · [`src/mux/machines/roster.rs`](../../../src/mux/machines/roster.rs) · [`src/extras.rs`](../../../src/extras.rs) |
| **Kanıtlayan testler** | [`machines.sh`](../../../tests/machines.sh) · [`network.py`](../../../tests/network.py) |

[KOVAN haritası](README.md)

<!-- end -->
