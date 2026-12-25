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
 q quit  r restart  D with dependents  s stop/start  o open
 a all logs  h history  PgUp/PgDn/←/→/End scroll
```

Kısa komutlar ve seçenekler:

```sh
caravan-services init                  # örnek yapılandırma yazar, var olan dosyaya dokunmaz
caravan-services check                 # dosyayı denetler, başlatma sırasını gösterir
caravan-services --only api,web        # yalnızca bunları ve bağımlılıklarını başlatır
caravan-services --group backend       # yalnızca bu gruptakileri ve bağımlılıklarını başlatır
caravan-services --log-dir logs        # çıktıları logs/api.log gibi dosyalara da yazar
```

| Tuş | İşlev |
| --- | --- |
| `↑` `↓` veya `k` `j` | Servis seçer |
| `a` | Bütün servislerin logunu birlikte gösterir |
| `h` | Olay geçmişini gösterir: ne başladı, çöktü, yeniden başladı |
| `r` | Seçili servisi yeniden başlatır |
| `D` | Seçili servisi, ona doğrudan veya dolaylı bağımlı olanlarla birlikte yeniden başlatır |
| `o` | Servisin sayfasını tarayıcıda açar |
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

Düz çıktı bir terminale yazılırken servis adları renklenir (`NO_COLOR` ile kapatılabilir). `kill -USR1 <süreç>` yapılandırmayı yeniden okutur.

### Pencere

![Açık temada bağımlılık haritası](docs/ekran.png)

![Koyu temada yayılan bir hata](docs/ekran-koyu.png)

Pencere, servislerin canlı haritasıdır. Her servis bir düğüm, her bağımlılık bir oktur ve katmanlar soldan sağa dizilir. Bir servis hazır olunca ondan çıkan oklar yeşile dolar. Bir servis bozulunca ondan etkilenen yol kesikli kırmızı olur ve etkilenen düğümlerde hangi servisin beklendiği yazar. Kesik çerçeveli düğümler `once` işleridir.

Düğümde durum, port ve son iki dakikanın CPU (turuncu) ve bellek (mavi) çizgisi bulunur. Fare düğümün üzerine gelince durdurma, yeniden başlatma, bağımlılarıyla yeniden başlatma ve tarayıcıda açma düğmeleri çıkar. Düğüme tıklayınca logu alttaki çekmecede sekme olarak açılır. Çekmecenin üst kenarı sürüklenerek boyu değiştirilir. Dar pencerede harita yukarıdan aşağıya dizilir.

Çekmecedeki filtre düz metinle veya `/GET|POST/` gibi eğik çizgi arasında düzenli ifadeyle çalışır, büyük küçük harf ayırmaz. Bir satıra tıklamak onu, `Shift` ile tıklamak aralığı işaretler.

Pencere isteğe bağlıdır, çünkü GPUI büyük bir bağımlılıktır. Güncel kararlı Rust (1.101 ile denendi) gerekir:

```sh
cargo install --path . --locked --features gui
caravan-services --gui
```

Linux'ta derlemek için `libxkbcommon-x11-dev`, `libwayland-dev` ve `libfontconfig-dev`, çalıştırmak için bir Vulkan sürücüsü (örneğin `mesa-vulkan-drivers`) gerekir. Tema sistemden alınır, sağ üstteki düğmeyle açık veya koyu seçilebilir. Bu seçim saklanmaz.

| Tuş (macOS'ta `Ctrl` yerine `Cmd`) | İşlev |
| --- | --- |
| `↑` `↓` | Haritadaki önceki veya sonraki servisi seçer |
| `←` `→` | Okların yönünde bağımlılığa veya bağımlıya geçer |
| `Enter` | Seçili servisin sekmesini kalıcı yapar, yoksa sonraki seçim onun yerini alır |
| `Ctrl-R` | Seçili servisi yeniden başlatır |
| `Ctrl-D` | Bağımlılarıyla birlikte yeniden başlatır |
| `Ctrl-S` | Seçili servisi durdurur, duruyorsa başlatır |
| `Ctrl-O` | Servisin sayfasını tarayıcıda açar |
| `Ctrl-Shift-R` | Yapılandırma dosyasını yeniden okur |
| `Ctrl-F` | Log filtresine geçer |
| `Ctrl-E` | Bir önceki hata satırına gider |
| `Ctrl-C` | İşaretli satırları, yoksa gösterilenlerin hepsini kopyalar |
| `Ctrl-J` | Çekmeceyi açar veya kapatır |
| `Alt-↑` `Alt-↓` | Çekmeceyi büyütür veya küçültür |
| `Ctrl-Tab` (macOS'ta da `Ctrl`) | Sonraki sekmeye geçer |
| `Ctrl-Shift-W` | Sekmeyi kapatır |
| `Esc` | Filtreyi ve işareti temizler |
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
env_file = ".env"
environment = { MODE = "dev" }
ready_http = "http://127.0.0.1:3000/health"
health_interval_secs = 10
restart = "on-failure"
watch = ["src"]
groups = ["backend"]
depends_on = ["migrate"]
```

| Alan | Anlamı | Varsayılan |
| --- | --- | --- |
| `command` | `/bin/sh -c` ile çalışan komut | zorunlu |
| `directory` | Çalışma dizini, TOML dosyasının dizinine göre | TOML dosyasının dizini |
| `environment` | Mevcut ortama eklenen değişkenler, değerler tırnaklı metin | boş |
| `env_file` | `AD=değer` satırlarından oluşan dosya, TOML dosyasının dizinine göre. Aynı ad `environment` içinde de varsa o geçerlidir | yok |
| `depends_on` | Önce hazır olması gereken servisler | boş |
| `ready_port` | Bağlantı kabul edince servisi hazır sayan yerel TCP portu, her serviste farklı | yok |
| `ready_http` | 2xx veya 3xx yanıt verince servisi hazır sayan yerel `http://` adresi | yok |
| `once` | `true` ise servis bir kez çalışıp biten iştir, bağımlıları başarıyla bitmesini bekler | `false` |
| `ready_timeout_secs` | Hazır olması için tanınan süre (1-3600), `once` işlerinde kullanılmaz | 30 |
| `restart` | `"on-failure"` ise hata veren servis kendiliğinden yeniden başlar | `"never"` |
| `health_interval_secs` | Hazır olduktan sonra `ready_port` veya `ready_http` denetimini bu aralıkla yineler (1-3600) | yinelenmez |
| `watch` | Değişince servisi yeniden başlatan dosya ve dizinler, servisin çalışma dizinine göre | boş |
| `groups` | `--group` ile seçilebilen grup adları | boş |
| `url` | Tarayıcıda açılan yerel `http://` adresi | `ready_http` sunucusunun ana sayfası |
| `stop_timeout_secs` | Kapanma isteğinden zorla öldürmeye kadar geçen süre (1-3600) | 5 |

## Nasıl çalışır

- **Sıra:** Bağımlılıklar hazır olunca servis başlar. `ready_port`, `ready_http` ve `once` alanlarından yalnızca biri kullanılabilir, hiçbiri yoksa servis başladığı anda hazır sayılır. Döngü varsa hiçbir servis başlamaz ve döngü gösterilir: `dependency cycle: a -> b -> a`. Bekleyen servisin logunda neyi beklediği yazar: `waiting for db`.
- **Süreçler:** Her servis kendi süreç grubunda çalışır. Kapanışta gruba `SIGTERM`, süre dolunca `SIGKILL` gönderilir. Bağımlı servisler, bağımlı oldukları servislerden önce kapanır. Ana süreç kendiliğinden biterse arkada bıraktığı alt süreçler de kapatılır.
- **Çıkış:** Aynı kapanış `q`, `Ctrl-C`, `SIGTERM`, `SIGHUP`, `SIGQUIT` ile, terminal penceresi kapanınca ve hata durumunda yapılır.
- **Yeniden deneme:** `restart = "on-failure"` ile bekleme 1, 2, 4, 8, 16 saniye diye artar ve 30 saniyede kalır. 10 denemeden sonra servis hatalı sayılır. 60 saniye ayakta kalan servis için sayaç sıfırlanır. Elle durdurulan servis kendiliğinden başlamaz.
- **Sağlık:** Yinelenen denetim art arda 3 kez başarısız olursa servis `degraded` olur. `restart = "on-failure"` varsa yeniden başlatılır, yoksa yanıt verince kendiliğinden `running` durumuna döner.
- **Dosya izleme:** İzlenen dosyaların adı, boyutu ve değişme zamanı yarım saniyede bir denetlenir. Değişiklik yarım saniye durulunca servis bir kez yeniden başlar. Gizli dosyalar ile `target`, `node_modules` ve `__pycache__` dizinleri atlanır.
- **Bağımlılarla yeniden başlatma:** Önce bağımlılar kapanır, sonra servisin kendisi, ardından hepsi başlatma sırasıyla yeniden başlar. Zincir bitmiş `once` işlerinden de geçer ve **bu işler yeniden çalışır**, çünkü yaptıkları iş eski servisle birlikte kaybolmuş olabilir (örneğin geçici bir veritabanındaki tablolar). Bu yüzden `once` komutları yinelenmeye uygun olmalıdır. Uygun olmayan bir iş varsa servisi `r` ile tek başına yeniden başlatabilirsiniz. Hata vermiş bağımlılar da yeniden denenir, elle durdurulan servisler başlatılmaz.
- **Hazırlık komutu:** Ayrı bir "önce çalıştır" alanı yoktur. `once = true` olan bir servis aynı işi görür, üstelik kendi logu, durumu ve zaman sınırı olur ve birden çok servis onu bekleyebilir.
- **Dolu port:** Port başka bir programdaysa adı ve süreç numarası yazılır: `port 5432 is already in use by postgres (process 812)`.
- **Kaynak kullanımı:** CPU ve bellek iki saniyede bir, servisin bütün süreç grubu için toplanır. %100, bir çekirdeğin tamamıdır.
- **Yeniden okuma:** Değişmeyen servisler çalışmaya devam eder, değişenler yeniden başlar, silinenler kapanır, yeniler başlar. Dosya hatalıysa neden gösterilir ve eski ayar kullanılmaya devam eder.
- **Pencere:** Servisleri ayrı bir iş parçacığı yürütür, çizim onları bekletmez. Pencere, bütün servisler kapanana kadar açık kalır. Kapatma düğmesi, tuşlar, sinyaller, pencerenin zorla kapatılması ve ekran sunucusunun ölmesi testlerde denenir.
- **Hata:** Ekranda bir servis hata verirse diğerleri çalışmaya devam eder, servisi `r` ile yeniden başlatabilirsiniz. Düz çıktıda ilk hata bütün servisleri kapatır.
- **Çıkış kodu:** Başarıda ve kullanıcı isteğiyle kapanışta 0 (`| head` gibi çıktıyı okuyan program kapanınca da), yapılandırma veya servis hatasında 1, yanlış argümanda 2. Ekrandan çıkarken hatalı durumda servis varsa kod yine 1 olur.
- **Loglar:** Servis başına son 2000 satır bellekte tutulur, 4096 bayttan uzun satırlar bölünür. Program yetişemezse servis yazarken bekler, bellek büyümez. `--log-dir` dosyaları 5 MiB olunca `api.log.1` adını alır, yani servis başına en çok 10 MiB yer tutar. Dosyaları yalnızca kullanıcının kendisi okuyabilir.

## Sınırlar

- Yapılandırma dosyası izlenmez, değişiklik `R` ile, penceredeki düğmeyle veya düz çıktıda `SIGUSR1` ile okunur. `env_file` değişikliği de böyle okunur ama ayrıca uyarısı yoktur. Dosya değiştiyse `r` eski ayarla çalıştırır ve bunu servisin logunda söyler.
- macOS'ta çalıştırma **denenmedi**. Geliştirme ve testler Linux'ta yapıldı. macOS (Apple Silicon) hedefi için yalnızca derleyici ve clippy denetimi yapıldı. Pencere için bu denetimde Linux'ta üretilemeyen gölgelendirici dosyasının yerine boş dosya kondu, yani pencere bir Mac'te ne derlendi ne açıldı. Mac'e özgü olan CPU ve bellek ölçümü (`ps`), port sahibini bulma (`lsof`) ve tarayıcı açma (`open`) da denenmedi. `ps` ve `lsof` çıktısını okuyan kısımların Linux'ta birim testi var.
- macOS'ta pencereden çıkarken GPUI programı kendisi bitirdiği için hatalı servis varken çıkış kodu 1 yerine 0 olabilir.
- Pencere Linux'ta sanal bir X11 ekranında (Xvfb) yazılımla çizilerek denendi. Wayland ve gerçek ekran kartı denenmedi.
- Windows desteklenmez.
- Program `SIGKILL` ile öldürülürse kapanış kodu çalışamaz ve servisler geride kalır.
- `setsid` gibi yollarla süreç grubundan ayrılan süreçler izlenmez ve kapatılmaz. Servisler ön planda çalışmalıdır, kendini arka plana atan bir komut bitmiş sayılır.
- Sahipsiz süreçleri toplamayan bir init ile çalışan konteynerlerde ölü alt süreçler yaşıyor görünür. Kapanış bu durumda uzar ve hata bildirilebilir.
- Durdurma ve `r` ile yeniden başlatma yalnızca seçili servisi etkiler, ona bağımlı servisler çalışmaya devam eder.
- Hazır olma denetimi yalnızca yerel adreslere yapılır, HTTPS desteklenmez.
- Servislerin standart girdisi kapalıdır, klavye bekleyen komutlar çalışmaz.
- Logların renkleri kaldırılır ve satır sonu gelmeden gösterilmez. Çıktısı terminal olmayınca tamponlayan programların logları gecikebilir.
- Servisin kendi yazdığı gizli değerler gizlenmez. Program ortam değişkenlerini ve komutları ekrana yazmaz, yapılandırma hataları da ortam değerlerini içermez, yalnızca satırı ve alanı gösterir.
- Bellek, süreçlerin toplamıdır, paylaşılan bellek birden çok sayılır. Başka kullanıcının sürecindeki dolu portun sahibi gösterilemez.
- `watch` en fazla 10.000 dosya izler, aşılırsa bunu yazar ve izlemeyi bırakır. Servis izlenen dizine kendisi yazarsa durmadan yeniden başlar.
- Tarayıcıda açma Linux'ta `xdg-open` ister. Testlerde ve denemede gerçek tarayıcı açılmadı.
- Log filtresi, hataya atlama ve kopyalama yalnızca pencerededir. Hata satırı, içinde `error`, `failed`, `panic` gibi bir sözcük geçen satırdır.
- Olay geçmişi son 2000 olayı tutar ve program kapanınca silinir.
- En fazla 64 servis ve 1 MiB yapılandırma dosyası kabul edilir.
