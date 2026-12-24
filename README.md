# caravan-services

Projenin servislerini birlikte çalıştırır. Servisleri bir TOML dosyasından okur, bağımlılık sırasıyla başlatır, loglarını tek terminal ekranında veya bir pencerede gösterir ve çıkarken başlattığı süreç gruplarının hepsini kapatır.

## Çalıştırma

Rust kurulu bir makinede:

```sh
cargo run --locked -- example/caravan-services.toml
```

Örnek dosya `python3` kullanır ve 15432 portunu açar. `cargo install --path .` ile kurduktan sonra, `caravan-services.toml` dosyasının bulunduğu dizinde yalnızca `caravan-services` yazabilirsiniz.

```text
┌ Services ──┐┌ api ─────────────────────────────────────────┐
│running  db ││-- waiting for db                             │
│running  api││-- started, process 3844                      │
│running  web││dev request 1                                 │
└────────────┘└──────────────────────────────────────────────┘
 q quit  r restart  s stop/start  R reload  ↑/↓ select
 a all logs  PgUp/PgDn/←/→/End scroll
```

| Tuş | İşlev |
| --- | --- |
| `↑` `↓` veya `k` `j` | Servis seçer |
| `a` | Bütün servislerin logunu birlikte gösterir |
| `r` | Seçili servisi yeniden başlatır |
| `s` | Seçili servisi durdurur, duruyorsa başlatır |
| `R` | Yapılandırma dosyasını yeniden okur |
| `PgUp` `PgDn` | Logu sayfa sayfa kaydırır |
| `←` `→` | Uzun satırları yana kaydırır |
| `End` | Logun sonuna döner ve yeni satırları izler |
| `q` veya `Ctrl-C` | Servisleri kapatıp çıkar, ikinci basış beklemeden öldürür |

Terminal yoksa (boru, CI) ya da `--plain` verilirse loglar satır satır yazılır:

```text
db  | -- started, process 3453
api | -- waiting for db
db  | -- ready on port 15432
api | -- started, process 3457
api | dev request 1
```

### Pencere

![Açık temada bütün servislerin özeti ve çıktısı](docs/ekran.png)

![Koyu temada seçili servis](docs/ekran-koyu.png)

Solda servisler durumu, portu ve çalışma süresiyle listelenir. Sağda seçili servisin süreç numarası, bağımlılıkları, yeniden başlatma sayısı, düğmeleri ve aranabilir çıktısı bulunur. "Stop all" bütün servisleri kapanıştaki sırayla durdurur, "Start all" durmuş ve hatalı olanları başlatır. Dar pencerede liste üste alınır.

Pencere isteğe bağlıdır, çünkü GPUI büyük bir bağımlılıktır. Güncel kararlı Rust (1.101 ile denendi) gerekir:

```sh
cargo install --path . --locked --features gui
caravan-services --gui
```

Linux'ta derlemek için `libxkbcommon-x11-dev`, `libwayland-dev` ve `libfontconfig-dev`, çalıştırmak için bir Vulkan sürücüsü (örneğin `mesa-vulkan-drivers`) gerekir. Tema sistemden alınır, araç çubuğundaki düğmeyle açık veya koyu seçilebilir. Bu seçim saklanmaz.

| Tuş (macOS'ta `Ctrl` yerine `Cmd`) | İşlev |
| --- | --- |
| `↑` `↓` | Servis veya bütün servisleri seçer |
| `Ctrl-R` | Seçili servisi yeniden başlatır |
| `Ctrl-S` | Seçili servisi durdurur, duruyorsa başlatır |
| `Ctrl-Shift-R` | Yapılandırma dosyasını yeniden okur |
| `Ctrl-F` | Gösterilen logda arama, büyük küçük harf ayırmaz |
| `Esc` | Aramayı temizler |
| `Ctrl-Q` `Ctrl-W` | Servisleri kapatıp çıkar, ikinci basış beklemeden öldürür |

Simgeler [Lucide](https://lucide.dev) projesindendir, lisansı `assets/icons/LICENSE` dosyasındadır.

## Yapılandırma

```toml
[services.db]
command = "postgres -D data"
ready_port = 5432

[services.migrate]
command = "npm run migrate"
directory = "backend"
once = true
depends_on = ["db"]

[services.api]
command = "npm run dev"
directory = "backend"
environment = { MODE = "dev" }
ready_http = "http://127.0.0.1:3000/health"
restart = "on-failure"
depends_on = ["migrate"]
```

| Alan | Anlamı | Varsayılan |
| --- | --- | --- |
| `command` | `/bin/sh -c` ile çalışan komut | zorunlu |
| `directory` | Çalışma dizini, TOML dosyasının dizinine göre | TOML dosyasının dizini |
| `environment` | Mevcut ortama eklenen değişkenler, değerler tırnaklı metin | boş |
| `depends_on` | Önce hazır olması gereken servisler | boş |
| `ready_port` | Bağlantı kabul edince servisi hazır sayan yerel TCP portu, her serviste farklı | yok |
| `ready_http` | 2xx veya 3xx yanıt verince servisi hazır sayan yerel `http://` adresi | yok |
| `once` | `true` ise servis bir kez çalışıp biten iştir, bağımlıları başarıyla bitmesini bekler | `false` |
| `ready_timeout_secs` | Hazır olması için tanınan süre (1-3600), `once` işlerinde kullanılmaz | 30 |
| `restart` | `"on-failure"` ise hata veren servis kendiliğinden yeniden başlar | `"never"` |
| `stop_timeout_secs` | Kapanma isteğinden zorla öldürmeye kadar geçen süre (1-3600) | 5 |

## Nasıl çalışır

- **Sıra:** Bağımlılıklar hazır olunca servis başlar. `ready_port`, `ready_http` ve `once` alanlarından yalnızca biri kullanılabilir, hiçbiri yoksa servis başladığı anda hazır sayılır. Döngü varsa hiçbir servis başlamaz ve döngü gösterilir: `dependency cycle: a -> b -> a`. Bekleyen servisin logunda neyi beklediği yazar: `waiting for db`.
- **Süreçler:** Her servis kendi süreç grubunda çalışır. Kapanışta gruba `SIGTERM`, süre dolunca `SIGKILL` gönderilir. Bağımlı servisler, bağımlı oldukları servislerden önce kapanır. Ana süreç kendiliğinden biterse arkada bıraktığı alt süreçler de kapatılır.
- **Çıkış:** Aynı kapanış `q`, `Ctrl-C`, `SIGTERM`, `SIGHUP`, `SIGQUIT` ile, terminal penceresi kapanınca ve hata durumunda yapılır.
- **Yeniden deneme:** `restart = "on-failure"` ile bekleme 1, 2, 4, 8, 16 saniye diye artar ve 30 saniyede kalır. 10 denemeden sonra servis hatalı sayılır. 60 saniye ayakta kalan servis için sayaç sıfırlanır. Elle durdurulan servis kendiliğinden başlamaz.
- **Yeniden okuma:** Değişmeyen servisler çalışmaya devam eder, değişenler yeniden başlar, silinenler kapanır, yeniler başlar. Dosya hatalıysa neden gösterilir ve eski ayar kullanılmaya devam eder.
- **Pencere:** Servisleri ayrı bir iş parçacığı yürütür, çizim onları bekletmez. Pencere, bütün servisler kapanana kadar açık kalır. Kapatma düğmesi, tuşlar, sinyaller, pencerenin zorla kapatılması ve ekran sunucusunun ölmesi testlerde denenir.
- **Hata:** Ekranda bir servis hata verirse diğerleri çalışmaya devam eder, servisi `r` ile yeniden başlatabilirsiniz. Düz çıktıda ilk hata bütün servisleri kapatır.
- **Çıkış kodu:** Başarıda ve kullanıcı isteğiyle kapanışta 0 (`| head` gibi çıktıyı okuyan program kapanınca da), yapılandırma veya servis hatasında 1, yanlış argümanda 2. Ekrandan çıkarken hatalı durumda servis varsa kod yine 1 olur.
- **Loglar:** Servis başına son 2000 satır bellekte tutulur, 4096 bayttan uzun satırlar bölünür. Program yetişemezse servis yazarken bekler, bellek büyümez.

## Sınırlar

- Yapılandırma dosyası izlenmez, değişiklik `R` ile veya penceredeki düğmeyle okunur. Düz çıktıda yeniden okuma yoktur. Dosya değiştiyse `r` eski ayarla çalıştırır ve bunu servisin logunda söyler.
- macOS'ta çalıştırma **denenmedi**. Geliştirme ve testler Linux'ta yapıldı. macOS (Apple Silicon) hedefi için yalnızca derleyici ve clippy denetimi yapıldı. Pencere için bu denetimde Linux'ta üretilemeyen gölgelendirici dosyasının yerine boş dosya kondu, yani pencere bir Mac'te ne derlendi ne açıldı.
- macOS'ta pencereden çıkarken GPUI programı kendisi bitirdiği için hatalı servis varken çıkış kodu 1 yerine 0 olabilir.
- Pencere Linux'ta sanal bir X11 ekranında (Xvfb) yazılımla çizilerek denendi. Wayland ve gerçek ekran kartı denenmedi.
- Windows desteklenmez.
- Program `SIGKILL` ile öldürülürse kapanış kodu çalışamaz ve servisler geride kalır.
- `setsid` gibi yollarla süreç grubundan ayrılan süreçler izlenmez ve kapatılmaz. Servisler ön planda çalışmalıdır, kendini arka plana atan bir komut bitmiş sayılır.
- Sahipsiz süreçleri toplamayan bir init ile çalışan konteynerlerde ölü alt süreçler yaşıyor görünür. Kapanış bu durumda uzar ve hata bildirilebilir.
- Durdurma ve yeniden başlatma yalnızca seçili servisi etkiler, ona bağımlı servisler çalışmaya devam eder.
- Hazır olma denetimi yalnızca yerel adreslere yapılır, HTTPS desteklenmez. Servis hazır olduktan sonra denetim yinelenmez.
- Servislerin standart girdisi kapalıdır, klavye bekleyen komutlar çalışmaz.
- Loglar diske yazılmaz, renkleri kaldırılır ve satır sonu gelmeden gösterilmez. Çıktısı terminal olmayınca tamponlayan programların logları gecikebilir.
- Servisin kendi yazdığı gizli değerler gizlenmez. Program ortam değişkenlerini ve komutları ekrana yazmaz, yapılandırma hataları da ortam değerlerini içermez, yalnızca satırı ve alanı gösterir.
- En fazla 64 servis ve 1 MiB yapılandırma dosyası kabul edilir.
