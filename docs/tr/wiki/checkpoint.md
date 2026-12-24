# Kayıt noktası ve kurtarma

**Düzeniniz kendiliğinden kaydedilir ve sunucu kaybolunca onu geri getirebilirsiniz.** Pencereler, paneller, klasörler, başlıklar ve sütunlar geri gelir. İçlerinde çalışanlar gelmez.

## Deneyin

Oturumlarım kayıtlı mı, değilse neden?

```sh
kovan -L kovan checkpoints
```

```text
studio: saved, last change written 12 min ago
review: NOT SAVED: more than 64 windows, last change written 3 h ago
```

Saatler önceki bir kayıt hata değildir: dosya yalnızca bir şey değişince yazılır. Kayıt başarısız olursa kenar çubuğunun son satırında **Kaydedilmiyor** yazar.

## Bir çökmeden sonra

Her zamanki gibi `kovan start` yazın. Son sunucu gitmiş ve düzeni saklanmışsa KOVAN önce sorar:

```text
Son "main" artık çalışmıyor. Düzeni saklandı: 3 pencere, 7 panel, kayıt 2 dakika önce.

  Enter  geri getir
  n      boş başla
```

Yalnızca o sunucunun sona erdiği kesinse sorar. Kesin değilse komutu yazar: oturumdan çıktığınızda ya da `--detach` ile hemen.

```sh
kovan -L kovan recover-workspace auto-1a2b3c4d-1766000000-4242-main recovered
```

İkinci ad sizindir; o adda bir oturum henüz olmamalıdır.

## Ne geri gelir?

| Geri gelir | Kaybolur |
| --- | --- |
| Pencereler ve bölünüşleri | Çalışan programlar |
| Her panelin klasörü ya da üstünde kalan en yakın klasör | Ekranda duranlar |
| Görev başlıkları ve sütunlar | Metin düzenleyicide kaydedilmemiş yazı |
| Her panelde kendi kabuğunuz | Ajanın kendisi |

**Orada bir ajan mı vardı?** Kurtarma, paneli ve o klasördeki son konuşmayı açan satırı yazar. Satırı siz çalıştırırsınız. KOVAN kendiliğinden ajan başlatmaz.

## Bilmekte yarar var

- **Kim kaydeder?** Her oturumun ilk kenar çubuğu, en çok 30 saniyede bir. Kenar çubuğu yoksa kayıt da yoktur.
- **Elle.** `kovan -L kovan -t main save-workspace before-review` düzeni sizin verdiğiniz adla saklar. Kendi kayıt noktanız asla temizlenmez.
- **Denemek bir şey kaybettirmez.** Bir klasör eksikse ya da bir kabuk hemen kapanırsa kayıt noktası kalır.
- **Kapatmak için** kenar çubuğunu açmadan önce `KOVAN_CHECKPOINTS=off` yazın.
- **Özeldir.** Dosyaları yalnızca siz okuyabilirsiniz ve bilgisayardan çıkmazlar. İçlerinde klasör adları ve başlıklar vardır; birini paylaşmadan önce bakın.

Bir işi başka bir ajana vermek için: [Devir](handoff.md).

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Sakladığı: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- Sakladığı: [Görev panosu](board.md). Her panele bir başlık ve bir sütun; ajanın şu anda ne yaptığından ayrı.

| | |
| --- | --- |
| **Komutlar** | [`kovan save-workspace`](../cli.md) · [`kovan recover-workspace`](../cli.md) · [`kovan checkpoints`](../cli.md) · [`kovan kept`](../cli.md) |
| **Ayarlar** | [`KOVAN_CHECKPOINTS`](../settings.md) |
| **Panel seçenekleri** | [`@kovan-unsaved`](../settings.md#panel-seçenekleri) |
| **Daha derine** | [Görev başlatma ve çalışma alanını kurtarma](../workspace-recovery.md) |
| **Kodda** | [`src/mux/workspace.rs`](../../../src/mux/workspace.rs) · [`src/mux/workspace/agents.rs`](../../../src/mux/workspace/agents.rs) · [`src/mux/workspace/data.rs`](../../../src/mux/workspace/data.rs) · [`src/mux/workspace/last.rs`](../../../src/mux/workspace/last.rs) · [`src/mux/workspace/made.rs`](../../../src/mux/workspace/made.rs) |
| **Kanıtlayan testler** | [`last_layout.py`](../../../tests/last_layout.py) · [`auto_checkpoint.sh`](../../../tests/auto_checkpoint.sh) · [`workspace.sh`](../../../tests/workspace.sh) · [`checkpoints.rs`](../../../tests/checkpoints.rs) · [`cut_save.sh`](../../../tests/cut_save.sh) · [`resume_offer.sh`](../../../tests/resume_offer.sh) · [`kept.sh`](../../../tests/kept.sh) · [`unsaved.sh`](../../../tests/unsaved.sh) |

[KOVAN haritası](README.md)

<!-- end -->
