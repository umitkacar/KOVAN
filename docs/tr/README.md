# KOVAN: Türkçe hızlı başlangıç

KOVAN, tmux üzerinde çalışan kodlama ajanlarını (Claude, Codex ve diğerleri) tek bir kenar çubuğundan izlemenizi ve yönetmenizi sağlar.

`kovan list` çıktısında `attention`, yeni açılan kenar çubuğunun dikkat işaretini gösterir. Engellenmiş veya kapanmış panellerde ve işi biten ajanın etkin olmayan panelinde `true` döner. Tek tarama, açık kenar çubuğunun hatırladığı çalışma durumundan boşa geçişleri göstermez.

## Dil

```sh
export KOVAN_LANGUAGE=tr
export KOVAN_LANGUAGE=en
```

- `export KOVAN_LANGUAGE=tr`: Türkçe arayüz
- `export KOVAN_LANGUAGE=en`: İngilizce arayüz

Ayar yoksa sistem dili kullanılır: `LC_ALL`, `LC_MESSAGES` veya `LANG` Türkçeyse (`tr_TR.UTF-8` gibi) arayüz Türkçe açılır.

Home ekranı ile `inbox` ve `wait` metin çıktılarında `blocked` için **SİZİ BEKLİYOR**, `idle` için **BEKLEMEDE** gösterilir. Açık sorunun bir izin olduğu kesinse `blocked` için **ONAY BEKLİYOR** yazar. Aramalarda, `--until` seçeneğinde ve JSON çıktısında `blocked` ve `idle` adları korunur. Çıkış kodları değişmez.

## Kurulum (Ubuntu ve macOS)

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/kovan-z/main/install.sh | sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

Ubuntu'da `~/.zshrc` yerine `~/.bashrc` yazın.

Yeni bir terminal açın:

```sh
kovan doctor
kovan demo
```

Satır satır anlatım: [Sıfırdan kurulum](from-zero.md).

Türkçe sayfalar: [kurulum](install.md), [ilk oturum](getting-started.md), [KOVAN'ı denemenin üç yolu](examples.md), [terminal rehberi](terminal-guide.md), [klavye](keyboard.md), [masa](desk.md), [makineler](machines.md), [iş tarifleri](workflows.md), [Flow](flow.md), [görev başlatma ve kurtarma](workspace-recovery.md), [canlı olaylar](live-events.md), [ayarlar](settings.md), [komut başvurusu](cli.md), [JSON arayüzleri](json-api.md), [iTerm2](iterm2.md), [sorun giderme](troubleshooting.md), [kavramlar](wiki/README.md).

KOVAN'ı geliştirenler için yazılmış on iki sayfa yalnızca İngilizcedir, çünkü neredeyse her gün değişirler: [ana rehber](../MASTER-GUIDE.md), [mimari](../architecture.md), [ajan durumu motoru](../agent-state-v2.md), [test](../testing.md), [dağıtım](../distribution.md), [ağ testi](../network-test.md), [karşılaştırma](../comparison.md), [masaüstü karşılaştırması](../competition.md), [eski karşılaştırma](../comparison-archive.md), [kalite incelemesi](../quality-audit.md), [yol haritası](../ROADMAP.md) ve [iş listesi](../BACKLOG.md).

## Panel önizlemesi

`kovan -L kovan -t studio preview %3 --json --lines 20` seçilen panelin son
20 satırını okur. Panel kimliğini aynı oturumda `list` ile bulun. Varsayılan
sınır 40 satırdır. `--lines` değeri 1 ile 500 arasında olmalıdır. Önizleme
tuş göndermez, odağı veya kopyalama kipini değiştirmez. Geçmişteki hassas
metinler de görünebilir. Sınır nedeniyle eski satırlar çıkarıldıysa
`truncated` değeri `true` olur. Kenar çubuğu, bulunamayan panel veya başka
bir oturuma ait panel için komut JSON yazmadan 1 koduyla çıkar.

## Panelde durum kelimeleri

| Kelime | Anlamı |
| --- | --- |
| ÇALIŞIYOR | Ajan şu an bir tur yürütüyor |
| BEKLEMEDE | Ajan hazır, yeni iş bekliyor |
| ARKA PLAN | Tur bitti, arka planda iş sürüyor |
| ASKIDA | Ajan devam etmek için bir yanıt veya başka bir görevin sonucunu bekliyor |
| ONAY BEKLİYOR | Bir izin istiyor |
| SİZİ BEKLİYOR | Bir yanıt, seçim veya onay istiyor; hangisi olduğu ekrandan kesin anlaşılmıyor |
| BİTTİ | Tur sonucu verdi |

Makine listesinde **RO** yalnız izlenen bir makineyi gösterir; o makinenin satırları durum kelimesinden sonra **%** taşır.

`kovan list` çıktısında `report`, panelin denetim karakterlerinden arındırılmış `@kovan-report` metnidir. Değer yoksa `null` döner. Raporun duruma etkisi 30 saniye sonra biter, metin temizlenene kadar görünür.
