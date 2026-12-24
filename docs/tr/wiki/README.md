# KOVAN haritası

16 kavramda KOVAN. Her birinin kısa bir sayfası var: nedir, nasıl görülür, neyi yapmaz ve kodda nerededir.

**Yeni misiniz?** [Kurun](../install.md), sonra [Sıfırdan kurulum](../from-zero.md). **Anlamadığınız bir ileti mi var?** [Sorun giderme](../troubleshooting.md). Komutların tam listesi İngilizcedir: [CLI reference](../../cli.md).

```mermaid
flowchart LR
  subgraph ground["Her şeyin temeli"]
    server["Sunucu ve oturum"]
    checkpoint["Kayıt noktası ve kurtarma"]
    check-up["Kontrol ve dil"]
  end
  subgraph see["Görmek"]
    sidebar["Kenar çubuğu"]
    agent-state["Ajan durumu"]
    live-events["Canlı olaylar"]
    question["Ajanın sorusu"]
    snapshot["Anlık görüntü"]
    desk["Masa"]
  end
  subgraph act["Ulaşmak"]
    attention["Sizi bekleyenler"]
    machines["Makineler"]
    launch["Başlatma"]
  end
  subgraph work["Birlikte çalışmak"]
    board["Görev panosu"]
    handoff["Devir"]
    flow["Flow (iş akışı)"]
    review["İnceleme"]
  end
  sidebar -->|üzerinde çalışır| server
  sidebar -->|gösterir| agent-state
  sidebar -->|gösterir| board
  sidebar -->|götürür| attention
  agent-state -->|üzerinde çalışır| server
  live-events -->|daha kesin yapar| agent-state
  question -->|okur| snapshot
  question -->|götürür| attention
  snapshot -->|okur| agent-state
  snapshot -->|okur| server
  attention -->|bekler| agent-state
  attention -->|gösterir| handoff
  desk -->|gösterir| agent-state
  desk -->|açar| server
  desk -->|okur| snapshot
  machines -->|parçasıdır| desk
  machines -->|okur| agent-state
  launch -->|açar| server
  launch -->|bekler| agent-state
  board -->|okur| agent-state
  handoff -->|taşır| board
  flow -->|iş verir| agent-state
  flow -->|üzerinde çalışır| machines
  flow -->|götürür| review
  checkpoint -->|saklar| server
  checkpoint -->|saklar| board
  review -->|bekler| attention
  check-up -->|okur| server
```

## Her şeyin temeli

- **[Sunucu ve oturum](server.md)** Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- **[Kayıt noktası ve kurtarma](checkpoint.md)** Kendiliğinden kaydedilen düzen; sunucu kaybolunca geri gelir. Yalnızca kabuklar.
- **[Kontrol ve dil](check-up.md)** Bu kurulum eksiksiz mi ve hangi dilde konuşuyor?

## Görmek

- **[Kenar çubuğu](sidebar.md)** Pencerenin solundaki liste: her ajan, durumu ve ona götüren tek tuş.
- **[Ajan durumu](agent-state.md)** Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- **[Canlı olaylar](live-events.md)** Claude Code ve Codex'in kendi kancalarıyla kendileri hakkında söyledikleri.
- **[Ajanın sorusu](question.md)** Sizi bekleyen ajanın sorusu, kelimesi kelimesine ve seçenekleriyle. KOVAN onu asla yanıtlamaz.
- **[Anlık görüntü](snapshot.md)** Bir sunucunun bütün panelleri tek okumada, JSON olarak: kim, durumu, nedeni ve okunduğu an.
- **[Masa](desk.md)** Solda bütün ajanlar, sağda tek canlı terminal; hiçbir panel yerinden oynamaz.

## Ulaşmak

- **[Sizi bekleyenler](attention.md)** Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut.
- **[Makineler](machines.md)** SSH ile başka bilgisayarlardaki ajanlar; yalnızca adını verdiğiniz bilgisayarlarda.
- **[Başlatma](launch.md)** Bir klasörde, bir görevle yeni ajan. Bir şey başlamadan önce hepsini görürsünüz.

## Birlikte çalışmak

- **[Görev panosu](board.md)** Her panele bir başlık ve bir sütun; ajanın şu anda ne yaptığından ayrı.
- **[Devir](handoff.md)** İş bir panelden ötekine bir notla geçer ve ancak kabul edilince geçerli olur.
- **[Flow (iş akışı)](flow.md)** Çok ajan için görev kuyruğu: verildi, görüldü, kabul edildi, başladı, soruldu, teslim edildi.
- **[İnceleme](review.md)** Değişikliği terminalde okuyun, pull request'i açın, yorumları ajana ulaştırın.

## Bu harita nasıl doğru kalıyor?

[`concepts.json`](../../wiki/concepts.json) dosyasından ve programın kendisinden üretilir: 38 komut, 14 ayar, 14 panel seçeneği, 67 modül, 61 test. Birinin kavramı yoksa ya da bir sayfa var olmayan bir şeyin adını anarsa `make check` hata verir. Adları ve en önemli sayıları betik denetler; cümleleri, o parçayı yazanlar koda karşı okudu.
