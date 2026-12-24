# Ajan durumu

**Her ajan için tek sözcük ve onun nedeni.** KOVAN, terminalde zaten görüneni okur. Ajana bir şey sormaz, bir şey yazmaz.

| Ekranda | JSON'da | Anlamı |
| --- | --- | --- |
| ÇALIŞIYOR | `working` | Bir tur sürüyor ya da arkada iş devam ediyor |
| SİZİ BEKLİYOR | `blocked` | Yanıtınızı ya da izninizi bekliyor |
| BİTTİ | `done` | Bitirdiğini söyledi |
| BEKLEMEDE | `idle` | Yazı alanı boş ve hazır |
| KAPALI | `down` | Program sona erdi, paneli duruyor |
| BELİRSİZ | `unknown` | KOVAN anlayamadı ve bunu söylüyor |

Daha ince dört sözcük de görülebilir: **ONAY BEKLİYOR**, izin isteyen bir `blocked`; **ARKA PLAN** ve **ASKIDA**, `working` türleri; **ESKİ** ise zamanında yeniden okunamayan bir satırdır.

## Deneyin

Bir oturumun bütün ajanları, durumları ve nedenleriyle:

```sh
kovan -L kovan -t main list
```

`state` yanıttır, `state_reason` arkasındaki kural, `state_source` ise tanıktır. Bir kuralı ajan olmadan denemek için ona bir ekran verin:

```sh
printf 'Allow command?\n' | kovan classify --agent codex
```

Yanıtı: `{"detail":"live_strong_blocker","state":"blocked"}`.

## Üç tanık

1. **Ekran.** Tanınan her ajanın kuralları, o anda görünen satırları okur. Ekrandaki bir soru kancaların önüne geçer.
2. **Ajanın kendi kancaları;** eklediyseniz. Turun başladığını ekrandan önce, bir sorunun açık olduğunu da bilirler. Onları ekranla yalnızca `kovan snapshot` birleştirir; `kovan list` yalnızca ekranı okur. [Canlı olaylar](live-events.md)
3. **Bildirim.** Bir programınız kendi paneli için söyleyebilir: `kovan report codex blocked`. 30 saniye geçerlidir; böylece ölmüş bir program "çalışıyor" demeyi sürdüremez. O süre içinde ekranın önüne geçer: bildiren, sözünden sorumludur.

Tanıklar anlaşamıyor ve hiçbiri kesin değilse durum `unknown` olur.

## Neyi söylemez?

- **`idle` bir davet değildir.** Boş bir yazı alanı, işin iyi yapıldığını ya da ajanın sizin için boşta olduğunu göstermez.
- **`done` ajanın kendi sözüdür.** Doğru olup olmadığını [incelemede](review.md) görürsünüz.
- **Yukarı mı kaydırdınız?** Konuşmanın eski bir bölümü şu an hakkında bir şey kanıtlamaz. Kopyalama kipinde durum `unknown` olur. Kendi görünümünde yukarı kaydırılmış bir Codex, soru olmadan da SİZİ BEKLİYOR görünür: en alta dönün.
- **Tanımadığı bir ajan** `unknown` olur, asla `idle` olmaz.

## Yanlış görünüyorsa

Önce nedene bakın: `state_reason` kuralın adını verir. Sık karşılaşılanlar [Sorun giderme](../troubleshooting.md) sayfasında. Yanlış okunan bir ekran değerli bir hata bildirimidir; göndermeden önce özel bilgileri çıkarın.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Üzerinde çalıştığı: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- Bunu gösteren: [Kenar çubuğu](sidebar.md). Pencerenin solundaki liste: her ajan, durumu ve ona götüren tek tuş.
- Bunu daha kesin yapan: [Canlı olaylar](live-events.md). Claude Code ve Codex'in kendi kancalarıyla kendileri hakkında söyledikleri.
- Bunu okuyan: [Anlık görüntü](snapshot.md). Bir sunucunun bütün panelleri tek okumada, JSON olarak: kim, durumu, nedeni ve okunduğu an.
- Bunu bekleyen: [Sizi bekleyenler](attention.md). Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut.
- Bunu gösteren: [Masa](desk.md). Solda bütün ajanlar, sağda tek canlı terminal; hiçbir panel yerinden oynamaz.
- Bunu okuyan: [Makineler](machines.md). SSH ile başka bilgisayarlardaki ajanlar; yalnızca adını verdiğiniz bilgisayarlarda.
- Bunu bekleyen: [Başlatma](launch.md). Bir klasörde, bir görevle yeni ajan. Bir şey başlamadan önce hepsini görürsünüz.
- Bunu okuyan: [Görev panosu](board.md). Her panele bir başlık ve bir sütun; ajanın şu anda ne yaptığından ayrı.
- Buna iş veren: [Flow (iş akışı)](flow.md). Çok ajan için görev kuyruğu: verildi, görüldü, kabul edildi, başladı, soruldu, teslim edildi.

| | |
| --- | --- |
| **Komutlar** | [`kovan classify`](../../cli.md#classify) · [`kovan report`](../../cli.md#report) · [`kovan observe`](../../cli.md) |
| **Ayarlar** | [`KOVAN_ACTIVITY_FILE`](../../settings.md) |
| **Panel seçenekleri** | [`@kovan-agent`](../../settings.md#pane-options) · [`@kovan-report`](../../settings.md#pane-options) · [`@kovan-report-owner`](../../settings.md#pane-options) · [`@kovan-sample`](../../settings.md#pane-options) |
| **Daha derine** | [KOVAN Agent State Engine v2](../../agent-state-v2.md) (İngilizce) |
| **Kodda** | [`src/detect/mod.rs`](../../../src/detect/mod.rs) · [`src/detect/manifest.rs`](../../../src/detect/manifest.rs) · [`src/detect/claude_capture.rs`](../../../src/detect/claude_capture.rs) · [`src/detect/launcher.rs`](../../../src/detect/launcher.rs) · [`src/detect/startup.rs`](../../../src/detect/startup.rs) · [`src/mux/join.rs`](../../../src/mux/join.rs) · [`src/mux/lifecycle.rs`](../../../src/mux/lifecycle.rs) · [`src/mux/home/activity.rs`](../../../src/mux/home/activity.rs) · [`src/observe.rs`](../../../src/observe.rs) · [`src/observe/basic.rs`](../../../src/observe/basic.rs) · [`src/observe/claude.rs`](../../../src/observe/claude.rs) · [`src/observe/codex.rs`](../../../src/observe/codex.rs) · [`src/observe/petri.rs`](../../../src/observe/petri.rs) · [`src/observe/petri/orders.rs`](../../../src/observe/petri/orders.rs) · [`src/observe/timeline.rs`](../../../src/observe/timeline.rs) |
| **Kanıtlayan testler** | [`join.sh`](../../../tests/join.sh) · [`report.sh`](../../../tests/report.sh) · [`behind_shell.sh`](../../../tests/behind_shell.sh) · [`osc_progress.rs`](../../../tests/osc_progress.rs) · [`observe_v2.rs`](../../../tests/observe_v2.rs) |

[KOVAN haritası](README.md)

<!-- end -->
