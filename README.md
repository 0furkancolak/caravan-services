<img src="assets/logo/logo.svg" alt="" width="112">

# caravan-services

[English](README.en.md)

Projenin servislerini birlikte çalıştırır. Servisleri bir TOML dosyasından okur, bağımlılık sırasıyla başlatır, loglarını tek terminal ekranında veya bir pencerede gösterir ve çıkarken başlattığı süreç gruplarının hepsini kapatır.

## Kurulum

**macOS**, [Homebrew](https://brew.sh) ile. Paket Apple Silicon ve Intel işlemcide çalışır:

```sh
brew install --cask 0furkancolak/tap/caravan-services
```

**Linux** için paket Releases sayfasındadır.

**Windows**, [Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install caravan-services
```

Kurulum dosyaları [son sürümün sayfasında](https://github.com/0furkancolak/caravan-services/releases/latest): Mac için `.dmg`, Windows için `-setup.exe`, Debian ve Ubuntu için `.deb`. Windows dosyası imzasız olduğu için ilk açılışta uyarı çıkar.

Güncel kararlı Rust (1.101 ile denendi) kurulu bir makinede, bu dizinde:

```sh
cargo install --path . --locked                  # yalnızca terminal
cargo install --path . --locked --features gui   # pencereyle birlikte
```

```sh
caravan-services --gui      # bu dizindeki dosyayla açar
caravan-services --choose   # önce dosyayı sorar
```

`--choose`, macOS'ta uygulamaya, Windows'ta `caravan-services.exe` dosyasına çift tıklamakla aynıdır. Dosyayı seçince veya yolunu yazıp `Enter`'a basınca servisler ve başlatma sırası gösterilir. Hiçbir komut, "Start" düğmesiyle ya da `Ctrl-Enter` (macOS'ta `Cmd-Enter`) ile onaylamadan çalışmaz.

Pencerede servisler başlatma sırasıyla listelenir. Her satırda durum, sağlık, port, CPU, bellek, çalışma süresi ve ihtiyaç duyduğu servisler yazar. Hatalı servisin satırında bunların yerine hatanın nedeni görünür. Seçili servisin ayrıntıları sağda, logu altta durur. Dar pencerede ayrıntılar düğmeyle açılır ve listenin yerine geçer. Log alanında seçili servisin logu, bütün servislerin logu ve olaylar arasında geçebilirsiniz.

Renkler sisteme uyar, sağ üstteki menüden açık veya koyu seçilebilir. Bu seçim saklanmaz. Komutlar bu menüde ve macOS'un menü çubuğunda da bulunur.

| Tuş (macOS'ta `Ctrl` yerine `Cmd`) | İşlev |
| --- | --- |
| `↑` `↓` | Listedeki önceki veya sonraki servisi seçer |
| `←` `→` | Seçili servisin ihtiyaç duyduğu veya ona ihtiyaç duyan servise geçer |
| `Enter` `Ctrl-I` | Ayrıntıları gösterir veya gizler |
| `Ctrl-S` | Seçili servisi durdurur, duruyorsa başlatır |
| `Ctrl-R` | Seçili servisi yeniden başlatır |
| `Ctrl-D` | Bağımlılarıyla birlikte yeniden başlatır |
| `Ctrl-O` | Servisin sayfasını tarayıcıda açar, dosya sorulurken dosya seçtirir |
| `Ctrl-Shift-S` `Ctrl-Shift-X` | Bütün servisleri başlatır veya durdurur |
| `Ctrl-Shift-R` | Yapılandırma dosyasını yeniden okur |
| `Ctrl-F` | Log filtresine geçer |
| `Ctrl-E` | Bir önceki hata satırına gider |
| `Ctrl-C` | İşaretli satırları, yoksa gösterilenlerin hepsini kopyalar |
| `Ctrl-J` | Logu gösterir veya gizler |
| `Alt-↑` `Alt-↓` | Log alanını büyütür veya küçültür |
| `Ctrl-Tab` (macOS'ta da `Ctrl`) | Sonraki loga geçer |
| `Ctrl-T` | Açık ve koyu renkler arasında geçer |
| `Esc` | Filtreyi ve işareti temizler |
| `Ctrl-Q` `Ctrl-W` | Servisleri kapatıp çıkar, ikinci basış beklemeden öldürür |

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
| `command` | `/bin/sh -c`, Windows'ta `cmd /c` ile çalışan komut. Windows'ta tek satır olabilir | zorunlu |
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
- **Süreçler:** Her servis kendi süreç grubunda çalışır. Kapanışta gruba `SIGTERM`, süre dolunca `SIGKILL` gönderilir. Windows'ta her servis kendi gizli konsoluyla bir iş nesnesinde (job object) çalışır: kapanışta o konsola `Ctrl+C` gönderilir, süre dolunca nesnedeki bütün süreçler sonlandırılır. Bağımlı servisler, bağımlı oldukları servislerden önce kapanır. Ana süreç kendiliğinden biterse arkada bıraktığı alt süreçler de kapatılır.
- **Çıkış:** Aynı kapanış `q`, `Ctrl-C`, `SIGTERM`, `SIGHUP`, `SIGQUIT` ile, terminal penceresi kapanınca ve hata durumunda yapılır. Windows'ta `Ctrl-Break` de aynı işi görür.
- **Yeniden deneme:** `restart = "on-failure"` ile bekleme 1, 2, 4, 8, 16 saniye diye artar ve 30 saniyede kalır. 10 denemeden sonra servis hatalı sayılır. 60 saniye ayakta kalan servis için sayaç sıfırlanır. Elle durdurulan servis kendiliğinden başlamaz.
- **Sağlık:** Yinelenen denetim art arda 3 kez başarısız olursa servis `degraded` olur. `restart = "on-failure"` varsa yeniden başlatılır, yoksa yanıt verince kendiliğinden `running` durumuna döner.
- **Dosya izleme:** İzlenen dosyaların adı, boyutu ve değişme zamanı yarım saniyede bir denetlenir. Değişiklik yarım saniye durulunca servis bir kez yeniden başlar. Gizli dosyalar ile `target`, `node_modules` ve `__pycache__` dizinleri atlanır.
- **Bağımlılarla yeniden başlatma:** Önce bağımlılar kapanır, sonra servisin kendisi, ardından hepsi başlatma sırasıyla yeniden başlar. Zincir bitmiş `once` işlerinden de geçer ve **bu işler yeniden çalışır**, çünkü yaptıkları iş eski servisle birlikte kaybolmuş olabilir (örneğin geçici bir veritabanındaki tablolar). Bu yüzden `once` komutları yinelenmeye uygun olmalıdır. Uygun olmayan bir iş varsa servisi `r` ile tek başına yeniden başlatabilirsiniz. Hata vermiş bağımlılar da yeniden denenir, elle durdurulan servisler başlatılmaz.
- **Hazırlık komutu:** Ayrı bir "önce çalıştır" alanı yoktur. `once = true` olan bir servis aynı işi görür, üstelik kendi logu, durumu ve zaman sınırı olur ve birden çok servis onu bekleyebilir.
- **Dolu port:** Port başka bir programdaysa adı ve süreç numarası yazılır: `port 5432 is already in use by postgres (process 812)`.
- **Kaynak kullanımı:** CPU ve bellek iki saniyede bir, servisin bütün süreç grubu için toplanır. %100, bir çekirdeğin tamamıdır.
- **Yeniden okuma:** Değişmeyen servisler çalışmaya devam eder, değişenler yeniden başlar, silinenler kapanır, yeniler başlar. Dosya hatalıysa neden gösterilir ve eski ayar kullanılmaya devam eder.
- **Pencere:** Servisleri ayrı bir iş parçacığı yürütür, çizim onları bekletmez. Pencere, bütün servisler kapanana kadar açık kalır. Kapatma düğmesi, tuşlar, sinyaller, pencerenin zorla kapatılması ve ekran sunucusunun ölmesi Linux'taki testlerde, sinyaller ve çıkış kodu macOS'taki testlerde de denenir.
- **Bulunamayan program:** Komuttaki bir program bulunamazsa (çıkış kodu 127) bu açıkça yazılır. Finder'dan açılan uygulama terminaldeki `PATH` değerini bilmez, `npm` gibi programlar bu yüzden bulunamayabilir. `environment` içinde `PATH` verebilir veya programı terminalden başlatabilirsiniz.
- **Hata:** Ekranda bir servis hata verirse diğerleri çalışmaya devam eder, servisi `r` ile yeniden başlatabilirsiniz. Düz çıktıda ilk hata bütün servisleri kapatır.
- **Çıkış kodu:** Başarıda ve kullanıcı isteğiyle kapanışta 0 (`| head` gibi çıktıyı okuyan program kapanınca da), yapılandırma veya servis hatasında 1, yanlış argümanda 2. Ekrandan çıkarken hatalı durumda servis varsa kod yine 1 olur.
- **Loglar:** Servis başına son 2000 satır bellekte tutulur, 4096 bayttan uzun satırlar bölünür. Program yetişemezse servis yazarken bekler, bellek büyümez. `--log-dir` dosyaları 5 MiB olunca `api.log.1` adını alır, yani servis başına en çok 10 MiB yer tutar. Dosyaları yalnızca kullanıcının kendisi okuyabilir. Windows'ta dosyalar bulundukları dizinin izinlerini alır, bu yüzden log dizinini kullanıcı profilinizin içinde tutabilirsiniz.

## Sınırlar

- Yapılandırma dosyası izlenmez, değişiklik `R` ile, penceredeki düğmeyle veya düz çıktıda `SIGUSR1` ile okunur. Windows'ta bu sinyal olmadığından düz çıktı, dosya değişince onu kendiliğinden okur. `env_file` değişikliği de böyle okunur ama ayrıca uyarısı yoktur. Dosya değiştiyse `r` eski ayarla çalıştırır ve bunu servisin logunda söyler.
- **macOS'ta denenenler** (macOS 27.3, Apple M4): Testlerin tamamı, `init`, `check`, `--only`, düz çıktı ve terminal ekranı. `Ctrl-C`, `SIGTERM`, kapanan terminal, çöken servis ve kapanan pencereden sonra alt süreçlerin de kalmadığı `ps` ile denetlendi. Dolu portun sahibi (`lsof`), CPU ve bellek ölçümü (`ps`) ve OrbStack ile iki konteyner denendi. Pencerede açık ve koyu renkler, Retina ekran, küçük boyut, dosya seçme penceresi, menü çubuğu ve `Cmd` kısayolları denendi.
- **macOS'ta denenmeyenler:** `caravan-services.app` paketinin kurulumu ve Finder'dan açılışı, gerçek bir tarayıcının açılması, gerçek bir Intel Mac (Intel sürümü Rosetta ile denendi) ve daha eski macOS sürümleri. Çift tıklamayla açılış Linux'ta aynı klasör yapısı ve kısa `PATH` ile denendi.
- `docker run` ile başlatılan konteynerin ana süreci `SIGTERM` sinyalini dikkate almıyorsa süre dolunca yalnızca `docker` komutu öldürülür, konteyner çalışmaya devam eder. `docker run --rm --init` kullanabilir ve yavaş kapanan konteynerler için `stop_timeout_secs` değerini artırabilirsiniz.
- Pencerenin önceki görünümü Linux'ta sanal bir X11 ekranında (Xvfb) yazılımla çizilerek denendi. Bugünkü görünüm orada henüz denenmedi, Wayland ve gerçek ekran kartı da denenmedi.
- **Windows:** Testler GitHub'ın Windows Server 2022 makinesinde çalışır, pencere orada yazılımla çizimle birkaç saniye açılıp ekran görüntüsüne bakıldı. Programı Windows'ta henüz kimse elle kullanmadı, Docker ile de denenmedi. Paket imzasızdır, tarayıcıyla indirildiğinde Windows ilk açılışta uyarır.
- Windows'ta `Ctrl+C` isteğine uymayan servis süre dolunca (Git Bash ile çalışan betikler ve `start /b` ile başlatılan programlar da böyledir), konsolu olmayan servis hemen sonlandırılır. Servisin çıktısı UTF-8 sayılır, eski kod sayfasıyla yazan programlarda Türkçe harfler bozuk görünebilir. `cmd`, komuttaki `%AD%` yerine değişkenin değerini koyar ve içindeki `&` gibi işaretleri komut sayar.
- Program `SIGKILL` ile öldürülürse kapanış kodu çalışamaz ve servisler geride kalır. Windows'ta servisler de programla birlikte sonlanır.
- `setsid` gibi yollarla süreç grubundan ayrılan süreçler izlenmez ve kapatılmaz. Servisler ön planda çalışmalıdır, kendini arka plana atan bir komut bitmiş sayılır.
- Sahipsiz süreçleri toplamayan bir init ile çalışan konteynerlerde ölü alt süreçler yaşıyor görünür. Kapanış bu durumda uzar ve hata bildirilebilir.
- Durdurma ve `r` ile yeniden başlatma yalnızca seçili servisi etkiler, ona bağımlı servisler çalışmaya devam eder.
- Hazır olma denetimi yalnızca yerel adreslere yapılır, HTTPS desteklenmez.
- Servislerin standart girdisi kapalıdır, klavye bekleyen komutlar çalışmaz.
- Logların renkleri kaldırılır ve satır sonu gelmeden gösterilmez. Çıktısı terminal olmayınca tamponlayan programların logları gecikebilir.
- Servisin kendi yazdığı gizli değerler gizlenmez. Program ortam değişkenlerini ve komutları ekrana yazmaz, yapılandırma hataları da ortam değerlerini içermez, yalnızca satırı ve alanı gösterir.
- Bellek, süreçlerin toplamıdır, paylaşılan bellek birden çok sayılır. macOS'ta sıkıştırılmış bellek sayılmaz, bellek darken değer olduğundan küçük görünebilir. Başka kullanıcının sürecindeki dolu portun sahibi gösterilemez.
- `watch` en fazla 10.000 dosya izler, aşılırsa bunu yazar ve izlemeyi bırakır. Servis izlenen dizine kendisi yazarsa durmadan yeniden başlar.
- `--choose` son seçilen dosyayı hatırlamaz. Linux'ta "Choose a file" düğmesi xdg-desktop-portal ister, yoksa yol elle yazılır. Linux'ta dosya seçme penceresinin kendisi denenmedi.
- Tarayıcıda açma Linux'ta `xdg-open` ister. Testlerde ve denemede gerçek tarayıcı açılmadı.
- Log filtresi, hataya atlama ve kopyalama yalnızca pencerededir. Hata satırı, içinde `error`, `failed`, `panic` gibi bir sözcük geçen satırdır.
- Olay geçmişi son 2000 olayı tutar ve program kapanınca silinir.
- En fazla 64 servis ve 1 MiB yapılandırma dosyası kabul edilir.

## Lisans

Program [Apache-2.0](LICENSE) lisanslıdır. İçindeki kitaplıkların ve [Lucide](https://lucide.dev) simgelerinin lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır. Güvenlik sorunları için [SECURITY.md](SECURITY.md), değişiklikler için [CHANGELOG.md](CHANGELOG.md) dosyasına bakabilirsiniz.
