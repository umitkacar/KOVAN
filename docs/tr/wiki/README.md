# KOVAN haritası

16 kavramda KOVAN. Her birinin kısa bir sayfası var: nedir, nasıl görülür, neyi yapmaz ve kodda nerededir.

**Yeni misiniz?** [Kurun](../install.md), sonra [Sıfırdan kurulum](../from-zero.md). **Anlamadığınız bir ileti mi var?** [Sorun giderme](../troubleshooting.md). Komutların tam listesi İngilizcedir: [CLI reference](../../cli.md).

## Her şeyin temeli

| Kavram | Tek cümleyle | Bağları |
| --- | --- | --- |
| **[Sunucu ve oturum](server.md)** | Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar. | taşıdığı: [Kenar çubuğu](sidebar.md), [Ajan durumu](agent-state.md), [Anlık görüntü](snapshot.md), [Masa](desk.md), [Başlatma](launch.md), [Kayıt noktası ve kurtarma](checkpoint.md), [Kontrol ve dil](check-up.md) |
| **[Kayıt noktası ve kurtarma](checkpoint.md)** | Kendiliğinden kaydedilen düzen; sunucu kaybolunca geri gelir. Yalnızca kabuklar. | sakladığı: [Sunucu ve oturum](server.md), [Görev panosu](board.md) |
| **[Kontrol ve dil](check-up.md)** | Bu kurulum eksiksiz mi ve hangi dilde konuşuyor? | okuduğu: [Sunucu ve oturum](server.md) |

## Görmek

| Kavram | Tek cümleyle | Bağları |
| --- | --- | --- |
| **[Kenar çubuğu](sidebar.md)** | Pencerenin solundaki liste: her ajan, durumu ve ona götüren tek tuş. | üzerinde çalıştığı: [Sunucu ve oturum](server.md)<br>gösterdiği: [Ajan durumu](agent-state.md), [Görev panosu](board.md)<br>götürdüğü: [Sizi bekleyenler](attention.md) |
| **[Ajan durumu](agent-state.md)** | Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte. | üzerinde çalıştığı: [Sunucu ve oturum](server.md) |
| **[Canlı olaylar](live-events.md)** | Claude Code ve Codex'in kendi kancalarıyla kendileri hakkında söyledikleri. | daha kesin yaptığı: [Ajan durumu](agent-state.md) |
| **[Ajanın sorusu](question.md)** | Sizi bekleyen ajanın sorusu, kelimesi kelimesine ve seçenekleriyle. KOVAN onu asla yanıtlamaz. | okuduğu: [Anlık görüntü](snapshot.md)<br>götürdüğü: [Sizi bekleyenler](attention.md) |
| **[Anlık görüntü](snapshot.md)** | Bir sunucunun bütün panelleri tek okumada, JSON olarak: kim, durumu, nedeni ve okunduğu an. | okuduğu: [Ajan durumu](agent-state.md), [Sunucu ve oturum](server.md) |
| **[Masa](desk.md)** | Solda bütün ajanlar, sağda tek canlı terminal; hiçbir panel yerinden oynamaz. | gösterdiği: [Ajan durumu](agent-state.md)<br>açtığı: [Sunucu ve oturum](server.md)<br>okuduğu: [Anlık görüntü](snapshot.md) |

## Ulaşmak

| Kavram | Tek cümleyle | Bağları |
| --- | --- | --- |
| **[Sizi bekleyenler](attention.md)** | Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut. | beklediği: [Ajan durumu](agent-state.md)<br>gösterdiği: [Devir](handoff.md) |
| **[Makineler](machines.md)** | SSH ile başka bilgisayarlardaki ajanlar; yalnızca adını verdiğiniz bilgisayarlarda. | parçası olduğu: [Masa](desk.md)<br>okuduğu: [Ajan durumu](agent-state.md) |
| **[Başlatma](launch.md)** | Bir klasörde, bir görevle yeni ajan. Bir şey başlamadan önce hepsini görürsünüz. | açtığı: [Sunucu ve oturum](server.md)<br>beklediği: [Ajan durumu](agent-state.md) |

## Birlikte çalışmak

| Kavram | Tek cümleyle | Bağları |
| --- | --- | --- |
| **[Görev panosu](board.md)** | Her panele bir başlık ve bir sütun; ajanın şu anda ne yaptığından ayrı. | okuduğu: [Ajan durumu](agent-state.md) |
| **[Devir](handoff.md)** | İş bir panelden ötekine bir notla geçer ve ancak kabul edilince geçerli olur. | taşıdığı: [Görev panosu](board.md) |
| **[Flow (iş akışı)](flow.md)** | Çok ajan için görev kuyruğu: verildi, görüldü, kabul edildi, başladı, soruldu, teslim edildi. | i̇ş verdiği: [Ajan durumu](agent-state.md)<br>üzerinde çalıştığı: [Makineler](machines.md)<br>götürdüğü: [İnceleme](review.md) |
| **[İnceleme](review.md)** | Değişikliği terminalde okuyun, pull request'i açın, yorumları ajana ulaştırın. | beklediği: [Sizi bekleyenler](attention.md) |

## Bu harita nasıl doğru kalıyor?

[`concepts.json`](../../wiki/concepts.json) dosyasından ve programın kendisinden üretilir: 38 komut, 13 ayar, 14 panel seçeneği, 69 modül, 62 test. Birinin kavramı yoksa ya da bir sayfa var olmayan bir şeyin adını anarsa `make check` hata verir. Adları ve en önemli sayıları betik denetler; cümleleri, o parçayı yazanlar koda karşı okudu.
