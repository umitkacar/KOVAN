[KOVAN](../../README.md) / [Türkçe](README.md)

# Klavye

En sık kullanılan tuşlar. Tüm ekranlar ve ayrıntılar için İngilizce asıl sayfa: [Keyboard reference](keyboard.md).

## Ana ekran (`kovan` veya `kovan home`, tmux dışında)

| Tuş | İşlem |
| --- | --- |
| **↑ ↓** · **j k** · fare tekerleği | Seçimi taşı |
| **Enter** · **o** | Seçili paneli aç |
| **p** | Seçili panelin salt okunur önizlemesi |
| **/** | Oturum, panel adı, pencere, görev ve durumda ara |
| **n** | Yalnız size ihtiyaç duyanlar (BEKLİYOR, BİTTİ, kapalı) |
| **N** (büyük) | Yeni ajan. Son satırda üç soru: hangi ajan, hangi klasör, hangi görev. Ardından `kovan launch` önizlemesi gelir; ajan ancak orada **Enter** ile başlar. **Esc** bir soru geri döner |
| **0** · **1**–**9** | Tüm çalışma alanları · yalnız o çalışma alanı |
| **Esc** | Aramayı ve süzgeçleri temizle |
| **r** | Şimdi yenile (kendiliğinden her üç saniyede) |
| **d** | Çevrimdışı demoyu başlat |
| **,** | Ayarları aç: **Enter** seçili anahtarı değiştirir, izin vermek için **e** ile onaylayın, **Esc** geri |
| **?** | Tuş yardımı |
| **q** | Çık |

## Kenar çubuğu (`kovan open`, `kovan start`)

| Tuş | İşlem |
| --- | --- |
| **↑ ↓** · **j k** | Odağı değiştirmeden seçimi taşı |
| **Enter** · tıklama | Seçili panele odaklan |
| **Tab** | Önceki panele dön |
| **/** | Ara; **Enter** eşleşmeye odaklanır, **Esc** temizler |
| **n** · **a** | Size ihtiyaç duyanlar · sonraki dikkat satırına atla |
| **q** | Yalnız bu kenar çubuğunu kapat |

## Masa rayı (`kovan desk`)

| Tuş | İşlem |
| --- | --- |
| **F9** | Raya odaklan |
| **F10** | Sağdaki terminale odaklan |
| **↑ ↓** · **j k** | Seçimi taşı |
| **Enter** | Etkileşimli masada seçili terminale odaklan |
| **/** | Grup, etiket ve durumda ara |
| **r** | Şimdi yenile (kendiliğinden her iki saniyede) |
| **n** | Yalnız size ihtiyaç duyanlar ve okunamayanlar, örneğin ulaşılamayan bir bilgisayar. **Esc** hepsini yeniden gösterir |
| **N** (büyük) | Seçili panelin yanında, onun klasöründe yeni ajan: oklarla seçin, **Enter** başlatır, başka her tuş geri döner. Yalnızca `desk --interactive` ile |
| **?** | Burada çalışan tuşları göster. Her tuş kapatır |
| **+ - =** | Yazıyı büyüt, küçült, sıfırla (X11'de GNOME Terminal) |
| **q** | Masayı kapat; kaynak oturumlar çalışmaya devam eder |

Makine masasında ayrıca **1**–**9** makineye atlar, **▾ / ▸** bir makineyi daraltır veya açar, **c** seçili makineyi daraltır, **C** hepsini daraltır, **a** hepsini açar.

## Görev panosu (`kovan board`)

| Tuş | İşlem |
| --- | --- |
| **← →** · **h l** | Şeritler arasında geç |
| **1 2 3 4** | Kartı yapılacak, yapılıyor, inceleme, bitti şeridine taşı |
| **Enter** | Kartın paneline odaklan ve panoyu kapat |
| **q** · **Esc** | Panoyu kapat |

## Faresiz kullanım

Her tıklamanın bir tuşu var. `kovan start` ile açılan oturumda **Ctrl-b ←** kenar çubuğuna geçirir; oradan **Tab** çıktığınız panele döndürür. Kenar çubuğunun üstündeki pencere adları için **Ctrl-b** ve pencerenin numarası, Ana ekranda dokuzuncudan sonraki çalışma alanları için **/** ve adı.

## Renksiz kullanım

`NO_COLOR=1` ([no-color.org](https://no-color.org)) ayarlıysa KOVAN kendi ekranlarını renksiz çizer. Durumlar sözle yazılır, **▌** seçimi, **▸** ya da **▶** etkin paneli gösterir. Kenar çubuğu, onu açan `kovan open` ya da `kovan start` komutunun ayarını alır; açık olanda **q** tuşuna basıp `kovan open` ile yeniden açın. Canlı terminal ve renkli önizlemeler, orada çalışan programın renklerini korur.
