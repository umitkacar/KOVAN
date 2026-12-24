# Ajanın sorusu

**Bir ajanın şu anda ne sorduğu, veri olarak: başlık, komut, her seçenek.** Böylece bir betik, bir telefon ya da başka bir ekran, terminaldeki sözlerin aynısını gösterebilir.

## Deneyin

```sh
kovan -L kovan question PIN
```

`PIN`, panelin tam adresidir; `kovan -L kovan snapshot` verir. Ajan olmadan, sakladığınız bir ekranla da deneyebilirsiniz:

```sh
kovan classify --agent claude --question < screen.txt
```

Soruyu yazar; bir soru tanımıyorsa `null` yazar.

## İçinde ne var?

| Alan | Ne söyler? |
| --- | --- |
| `kind` | `permission` (izin), `choice` (seçim), `start` (ilk görevden önce) ya da `unknown` |
| `title`, `detail` | Başlık ve altındaki satırlar |
| `command` | Yalnızca programın kendisinin komut olarak ayırdığı bölüm |
| `choices` | Her seçenek, numarası ve hangisinin işaretli olduğu |
| `truncated` | Eksik bir şey var; örneğin ekran çok kısaydı |
| `altered` | Kimsenin göremeyeceği bir işaret değiştirildi; böylece bir komut başka bir komut gibi görünemez |

## Neyi yapmaz?

- **Asla yanıtlamaz.** Bunun bir seçeneği yoktur. Terminalde ya da bilgisayarınızla eşleştirdiğiniz bir uygulamada siz yanıtlarsınız.
- **`null` "sorun yok" demek değildir.** KOVAN bu ekranda bir soru tanımıyor; bilmediği bir biçim orada duruyor olabilir.
- **İki ajanı tanır:** Claude Code ve Codex. Ötekiler için yanıt her zaman `null` olur.
- **Tahmin etmez.** Çözümleyemediği soru, boş metinlerle `unknown` olarak gelir. Kopyalama kipindeki bir panel ya da yukarı kaydırılmış bir ajan hata verir, çünkü altta bir soru bekliyor olabilir.
- **Ajanın sözlerini içerir;** komutları ve dosya yollarını da. Başkasına vermeden önce bakın.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Okuduğu: [Anlık görüntü](snapshot.md). Bir sunucunun bütün panelleri tek okumada, JSON olarak: kim, durumu, nedeni ve okunduğu an.
- Götürdüğü: [Sizi bekleyenler](attention.md). Şu anda size kimin ihtiyacı var, tek listede; ve bu olana kadar bekleyen bir komut.

| | |
| --- | --- |
| **Komutlar** | [`kovan question`](../../cli.md#question) |
| **Daha derine** | [JSON interfaces for automation](../../json-api.md) (İngilizce) |
| **Kodda** | [`src/mux/question.rs`](../../../src/mux/question.rs) · [`src/detect/question.rs`](../../../src/detect/question.rs) · [`src/detect/question_tests.rs`](../../../src/detect/question_tests.rs) |
| **Kanıtlayan testler** | [`question.sh`](../../../tests/question.sh) |

[KOVAN haritası](README.md)

<!-- end -->
