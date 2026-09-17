import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { desktop, duration, type Strategy } from './bridge';
import { Icon, Mark } from './Icons';
import { useEngine, type Entry } from './useEngine';
import { ConnectionCore, SpatialPage, useMotion } from './Motion';
import { AdvancedSettings } from './AdvancedSettings';

type Page = 'overview' | 'settings' | 'activity' | 'privacy';
const navigation = [
  { id: 'overview', label: 'Bağlantı', icon: 'overview' },
  { id: 'settings', label: 'Ayarlar', icon: 'settings' },
  { id: 'activity', label: 'Etkinlik', icon: 'activity' },
  { id: 'privacy', label: 'Gizlilik', icon: 'shield' },
] as const;
const profileNames: Record<Strategy, string> = {
  sni_split: 'SNI bölme',
  tls_record_split: 'TLS başlığını bölme',
  reverse_tls_split: 'Ters sıra · 2 bayt',
  reverse_sni_split: 'Ters sıra · SNI',
};
const profileDescriptions: Record<Strategy, string> = {
  sni_split: 'TLS ClientHello içindeki sunucu adının ortasından TCP paketini böler.',
  tls_record_split:
    'TLS ClientHello paketini ilk bayttan böler. SNI içermeyen başlangıçlarda da uygulanabilir.',
  reverse_tls_split:
    'İlk iki TLS baytını ayırır; devam parçasını önce, başlangıcı sonra gönderir. Ek bekleme eklemez.',
  reverse_sni_split:
    'SNI içinden böler; sonraki TCP parçasını önce gönderir. Gerçek akışın baytları değişmez.',
};

export default function App() {
  const [page, setPage] = useState<Page>('overview');
  useLayoutEffect(() => {
    window.scrollTo({ top: 0, behavior: 'instant' });
  }, [page]);
  const [setup, setSetup] = useState(false);
  const engine = useEngine();
  const motion = useMotion();
  const { snapshot, busy } = engine;
  const running = snapshot?.phase === 'running';
  const online = snapshot !== null;
  const status = running
    ? 'Motor çalışıyor'
    : snapshot?.phase === 'faulted'
      ? 'Motor hatası'
      : online
        ? 'DPI kapalı'
        : desktop
          ? 'Hizmet bağlı değil'
          : 'Geliştirme görünümü';
  const title =
    page === 'overview'
      ? 'Bağlantı merkezi'
      : page === 'settings'
        ? 'Tercihleriniz'
        : page === 'activity'
          ? 'Motor etkinliği'
          : 'Gizlilik ve güvenlik';
  const subtitle =
    page === 'overview'
      ? 'Yerel motorunuz. Bağlantınızın kontrolü sizde.'
      : page === 'settings'
        ? 'TairaDPI’nin ne zaman ve nasıl çalışacağını belirleyin.'
        : page === 'activity'
          ? 'Yalnızca bu oturumun motor olayları. Ziyaret geçmişiniz burada tutulmaz.'
          : 'Neyi yaptığımızı, neyi kaydetmediğimizi ve sınırlarımızı bilin.';

  return (
    <div className="app-shell" data-motion={motion.enabled ? 'full' : 'reduced'}>
      <aside className="sidebar">
        <button
          className="brand"
          onClick={() => setPage('overview')}
          aria-label="TairaDPI genel bakış"
        >
          <Mark />
          <span>
            Taira<span className="brand-light">DPI</span>
            <small>LOCAL NETWORK ENGINE</small>
          </span>
        </button>
        <div className="nav-label">KONTROL MERKEZİ</div>
        <nav aria-label="Ana menü">
          {navigation.map((item) => (
            <button
              key={item.id}
              className={`nav-item ${page === item.id ? 'selected' : ''}`}
              aria-current={page === item.id ? 'page' : undefined}
              onClick={() => setPage(item.id)}
            >
              <Icon name={item.icon} size={19} />
              {item.label}
              {page === item.id && <span className="nav-dot" />}
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="local-note">
            <span className="tiny-mark">
              <Icon name="device" size={17} />
            </span>
            <div>
              Yalnızca cihazınızda<small>Hesap yok. Telemetri yok.</small>
            </div>
          </div>
          <div className="sidebar-meta">
            <span>
              v0.3.0 <span className="alpha">ALPHA</span>
            </span>
            <span>Windows x64</span>
          </div>
        </div>
      </aside>

      <main>
        <div className="topbar">
          <div className="breadcrumb">
            TAIRADPI <span>/</span> {navigation.find((item) => item.id === page)?.label}
          </div>
          <div className="topbar-actions">
            <button
              className={`motion-button ${motion.enabled ? 'enabled' : ''}`}
              aria-label="3D hareketleri aç veya kapat"
              aria-pressed={motion.enabled}
              disabled={motion.systemReduced}
              onClick={() => motion.setAllowed(!motion.allowed)}
              title={
                motion.systemReduced
                  ? 'Windows hareketleri azalt ayarı etkin'
                  : 'Bu oturumda 3D hareketler'
              }
            >
              <Icon name="layers" size={15} /> 3D
            </button>
            <div className={`status-badge ${running ? 'green' : ''}`}>
              <span className="status-dot" />
              {status}
            </div>
          </div>
        </div>
        <SpatialPage pageKey={page} enabled={motion.enabled}>
          <header className="page-heading">
            <div>
              <div className="eyebrow">
                TAIRADPI /{' '}
                {page === 'overview'
                  ? '01'
                  : page === 'settings'
                    ? '02'
                    : page === 'activity'
                      ? '03'
                      : '04'}
              </div>
              <h1>{title}</h1>
              <p>{subtitle}</p>
            </div>
            <button
              className="icon-button"
              aria-label="Durumu yenile"
              title="Durumu yenile"
              disabled={!desktop || busy}
              onClick={() => void engine.refresh()}
            >
              <Icon name="refresh" size={19} />
            </button>
          </header>

          {!desktop && (
            <div className="preview-note">
              <Icon name="info" size={17} />
              <span>Geliştirme görünümü · Motor denetimi TairaDPI.exe içinde kullanılabilir.</span>
              <button onClick={() => setSetup(true)}>
                Kurulum <Icon name="arrow" size={15} />
              </button>
            </div>
          )}
          {engine.actionError && (
            <div className="error-note" role="alert">
              <Icon name="info" />
              <span>{engine.actionError}</span>
              <button
                className="icon-button"
                aria-label="Hata mesajını kapat"
                onClick={engine.dismissError}
              >
                <Icon name="close" size={17} />
              </button>
            </div>
          )}

          {page === 'overview' && (
            <>
              <section
                className={`connection-panel ${running ? 'connected' : ''}`}
                aria-labelledby="connection-title"
              >
                <div className="connection-content">
                  <div className="eyebrow">
                    <span className={`small-square ${running ? 'active' : ''}`} /> BAĞLANTI DURUMU
                  </div>
                  <h2 id="connection-title">
                    {running ? (
                      <>
                        Bağlantı motoru<span>devrede.</span>
                      </>
                    ) : snapshot?.phase === 'faulted' ? (
                      <>
                        Motor durduruldu.<span>Kontrol gerekli.</span>
                      </>
                    ) : (
                      <>
                        Bağlantıya hazır.<span>Kontrol sizde.</span>
                      </>
                    )}
                  </h2>
                  <p>
                    {running
                      ? 'TLS başlangıç paketleri cihazınızda işleniyor. Trafiğiniz uzak bir sunucuya yönlendirilmiyor.'
                      : 'DPI aşmayı açın, bağlantınızın kontrolünü elinize alın. Hesap oluşturmadan, trafik kaydı tutmadan.'}
                  </p>
                  <div className="connection-actions">
                    <button
                      className={`primary-button ${running ? 'stop' : ''}`}
                      disabled={!online || busy || (!snapshot?.driverReady && !running)}
                      onClick={() => void engine.toggle()}
                    >
                      <Icon name="power" size={18} />
                      {busy ? 'İşleniyor…' : running ? 'DPI’ı durdur' : 'DPI’ı başlat'}
                    </button>
                    <span>
                      {running ? (
                        <>
                          <span className="live-dot" />
                          {duration(snapshot.uptimeSeconds)}
                        </>
                      ) : (
                        'Siz açana kadar kapalı.'
                      )}
                    </span>
                  </div>
                </div>
                <ConnectionCore phase={snapshot?.phase ?? 'stopped'} enabled={motion.enabled} />
                <div className="connection-foot">
                  <Icon name={running ? 'check' : 'info'} size={16} />
                  <span>
                    {running
                      ? 'Motor aktif. Erişim başarısı ağınıza ve ISS’nizin DPI yöntemine bağlıdır.'
                      : online
                        ? (snapshot.message ??
                          (snapshot.driverReady
                            ? 'Hizmet hazır. Başlatmak için yönetici penceresi açılmaz.'
                            : 'WinDivert dosyaları doğrulanamadı. Hizmet kurulumunu kontrol edin.'))
                        : 'Başlamak için yerel TairaDPI hizmetinin kurulu olması gerekir.'}
                  </span>
                  {!online && (
                    <button onClick={() => setSetup(true)}>
                      Kurulum rehberi <Icon name="arrow" size={14} />
                    </button>
                  )}
                </div>
              </section>

              <div className="stat-strip" aria-label="Motor istatistikleri">
                <Metric
                  label="BÖLÜNEN PAKET"
                  value={online ? snapshot.split.toLocaleString('tr-TR') : '—'}
                  detail="Bu motor oturumu"
                />
                <Metric
                  label="İŞLENEN ADAY"
                  value={online ? snapshot.captured.toLocaleString('tr-TR') : '—'}
                  detail={
                    snapshot?.settings.tcpReassembly ? 'Giden TCP/443' : 'TLS başlangıç adayları'
                  }
                />
                <Metric
                  label="ÇALIŞMA SÜRESİ"
                  value={online ? duration(snapshot.uptimeSeconds) : '—'}
                  detail={running ? 'Motor çalışıyor' : 'Motorun başlaması bekleniyor'}
                />
                <Metric
                  label="PAKET HATASI"
                  value={online ? snapshot.errors.toLocaleString('tr-TR') : '—'}
                  detail="Motorun bildirdiği hatalar"
                />
              </div>

              <div className="overview-grid">
                <section className="preferences-panel">
                  <div className="section-heading">
                    <h3>Başlangıç tercihleri</h3>
                    <button className="text-button" onClick={() => setPage('settings')}>
                      Tüm ayarlar <Icon name="arrow" size={16} />
                    </button>
                  </div>
                  <Toggle
                    title="Windows ile DPI’ı başlat"
                    description="Bilgisayar açıldığında motor devreye girsin."
                    checked={snapshot?.settings.autoConnect ?? false}
                    disabled={!online || busy}
                    onChange={(value) =>
                      snapshot &&
                      void engine.configure({ ...snapshot.settings, autoConnect: value })
                    }
                  />
                  <Toggle
                    title="Arayüzü oturum açıldığında başlat"
                    description="Sistem tepsisinden kolayca erişin."
                    checked={engine.launchAtLogin}
                    disabled={!desktop || !engine.loginKnown || busy}
                    onChange={(value) => void engine.setLogin(value)}
                  />
                  <div className="profile-row">
                    <span>
                      <Icon name="settings" size={17} /> İşleme profili
                    </span>
                    <button onClick={() => setPage('settings')}>
                      {profileNames[snapshot?.settings.strategy ?? 'sni_split']}{' '}
                      <Icon name="arrow" size={15} />
                    </button>
                  </div>
                </section>
                <section className="privacy-panel">
                  <div className="privacy-icon">
                    <Icon name="shield" size={25} />
                  </div>
                  <h3>Cihazınızda işlenir.</h3>
                  <p>
                    Trafik kaydı, analiz servisi veya hesap yok. İşlem yalnızca kendi cihazınızda.
                  </p>
                  <button className="text-button" onClick={() => setPage('privacy')}>
                    Gizlilik yaklaşımımız <Icon name="arrow" size={17} />
                  </button>
                </section>
              </div>
              <div className="recent-row">
                <span className="eyebrow">SON ETKİNLİK</span>
                <span>{engine.entries[0]?.message ?? 'Henüz bir motor olayı yok.'}</span>
                <button className="text-button" onClick={() => setPage('activity')}>
                  Tümünü gör <Icon name="arrow" size={15} />
                </button>
              </div>
            </>
          )}

          {page === 'settings' && (
            <div className="settings-stack">
              <section className="content-panel">
                <div className="section-heading">
                  <div>
                    <span className="eyebrow">01 / BAŞLANGIÇ</span>
                    <h2>Otomatik başlatma</h2>
                  </div>
                  <Icon name="power" />
                </div>
                <Toggle
                  title="Windows ile DPI’ı başlat"
                  description="Windows hizmeti, oturum açılmasını beklemeden motoru başlatır. Varsayılan olarak kapalıdır."
                  checked={snapshot?.settings.autoConnect ?? false}
                  disabled={!online || busy}
                  onChange={(value) =>
                    snapshot && void engine.configure({ ...snapshot.settings, autoConnect: value })
                  }
                />
                <Toggle
                  title="Arayüzü oturum açıldığında başlat"
                  description="Arayüz sistem tepsisine küçültülmüş olarak açılır. Bu ayar DPI motorunu başlatmaz."
                  checked={engine.launchAtLogin}
                  disabled={!desktop || !engine.loginKnown || busy}
                  onChange={(value) => void engine.setLogin(value)}
                />
                <p className="fine-print">
                  Pencereyi kapatmak arayüzü tepsiye küçültür. Motoru durdurmak için “DPI’ı durdur”
                  düğmesini kullanın.
                </p>
              </section>
              <section className="content-panel">
                <div className="section-heading">
                  <div>
                    <span className="eyebrow">02 / PAKET İŞLEME</span>
                    <h2>İşleme profili</h2>
                  </div>
                  <Icon name="settings" />
                </div>
                <fieldset disabled={!online || running || busy}>
                  <legend className="sr-only">İşleme profili</legend>
                  {(
                    [
                      'sni_split',
                      'tls_record_split',
                      'reverse_tls_split',
                      'reverse_sni_split',
                    ] as const
                  ).map((strategy) => (
                    <label className="profile-option" key={strategy}>
                      <input
                        type="radio"
                        name="strategy"
                        value={strategy}
                        checked={(snapshot?.settings.strategy ?? 'sni_split') === strategy}
                        onChange={() =>
                          snapshot && void engine.configure({ ...snapshot.settings, strategy })
                        }
                      />
                      <span>
                        <strong>
                          {profileNames[strategy]}
                          {strategy === 'sni_split' && (
                            <span className="recommended">VARSAYILAN</span>
                          )}
                        </strong>
                        <small>{profileDescriptions[strategy]}</small>
                      </span>
                    </label>
                  ))}
                </fieldset>
                <p className="fine-print">
                  {running
                    ? 'Profil değiştirmek için önce motoru durdurun.'
                    : 'Bu profiller TCP/443 içindir. Parçalı ClientHello için aşağıdaki yeniden birleştirme modunu açın. QUIC ve DNS engelleri kapsam dışındadır.'}
                </p>
              </section>
              <AdvancedSettings
                settings={snapshot?.settings ?? null}
                disabled={!online || running || busy}
                onChange={(settings) => void engine.configure(settings)}
              />
              <section className="content-panel">
                <div className="section-heading">
                  <div>
                    <span className="eyebrow">04 / GÖRÜNÜM</span>
                    <h2>Hareket ve performans</h2>
                  </div>
                  <Icon name="layers" />
                </div>
                <Toggle
                  title="3D geçişler"
                  description={
                    motion.systemReduced
                      ? 'Windows hareketleri azalt tercihiniz uygulanıyor.'
                      : 'Kısa, etkileşimle çalışan geçişler. Bu tercih yalnızca mevcut arayüz oturumu için geçerlidir.'
                  }
                  checked={motion.enabled}
                  disabled={motion.systemReduced}
                  onChange={motion.setAllowed}
                />
                <p className="fine-print">
                  Sürekli animasyon yok. Gizlenen pencerede durum sorgulaması duraklatılır.
                </p>
              </section>
              <section className="setup-strip">
                <div>
                  <h3>Hizmet bağlantısı</h3>
                  <p>
                    {online
                      ? 'Yerel hizmetin kimliği doğrulandı.'
                      : (engine.connectionError ??
                        'Masaüstü uygulamasını ve Windows hizmetini kurun.')}
                  </p>
                </div>
                <button className="secondary-button" onClick={() => setSetup(true)}>
                  Kurulum rehberi <Icon name="arrow" size={16} />
                </button>
              </section>
            </div>
          )}

          {page === 'activity' && (
            <section className="content-panel activity-panel">
              <div className="section-heading">
                <div>
                  <span className="eyebrow">BU ARAYÜZ OTURUMU</span>
                  <h2>Motor günlüğü</h2>
                </div>
                <button
                  className="secondary-button"
                  disabled={engine.entries.length === 0}
                  onClick={engine.clearEntries}
                >
                  Listeyi temizle
                </button>
              </div>
              <dl className="engine-counters" aria-label="Gelişmiş motor sayaçları">
                <div>
                  <dt>Birleştirilen başlangıç</dt>
                  <dd>{snapshot ? snapshot.reassembled.toLocaleString('tr-TR') : '—'}</dd>
                </div>
                <div>
                  <dt>Gönderilen sahte paket</dt>
                  <dd>{snapshot ? snapshot.fakeSent.toLocaleString('tr-TR') : '—'}</dd>
                </div>
                <div>
                  <dt>Birleştirmeden iletilen</dt>
                  <dd>{snapshot ? snapshot.reassemblyBypassed.toLocaleString('tr-TR') : '—'}</dd>
                </div>
                <div>
                  <dt>Bekleyen akış / tampon</dt>
                  <dd>
                    {snapshot
                      ? `${snapshot.pendingFlows} / ${(snapshot.bufferedBytes / 1024).toFixed(1)} KiB`
                      : '—'}
                  </dd>
                </div>
              </dl>
              <div className="activity-notice">
                <Icon name="shield" size={18} />
                <span>
                  En fazla 50 olay bellekte tutulur. IP adresleri, alan adları ve paket içerikleri
                  kaydedilmez.
                </span>
              </div>
              {engine.entries.length ? (
                <ol className="event-list">
                  {engine.entries.map((entry) => (
                    <EventItem key={entry.id} entry={entry} />
                  ))}
                </ol>
              ) : (
                <div className="empty-state">
                  <div className="empty-icon">
                    <Icon name="activity" size={30} />
                  </div>
                  <h3>Henüz bir olay yok</h3>
                  <p>Motor başladığında, durduğunda veya bir hata oluştuğunda burada görünecek.</p>
                  <span className="eyebrow">ZİYARET GEÇMİŞİ TUTULMAZ</span>
                </div>
              )}
            </section>
          )}

          {page === 'privacy' && (
            <div className="settings-stack">
              <section className="privacy-intro">
                <Icon name="shield" size={36} />
                <h2>
                  Bağlantınızın verisi,
                  <br />
                  <em>sizin cihazınızda.</em>
                </h2>
                <p>
                  TairaDPI, ClientHello içindeki sunucu adını bölme noktasını bulmak için bellekte
                  okur. IP adresleri, alan adları ve paket içerikleri günlüğe yazılmaz veya bir
                  analiz servisine gönderilmez.
                </p>
              </section>
              <section className="content-panel">
                <PrivacyRow
                  title="Sıfır telemetri"
                  text="TairaDPI kodunda analitik, reklam SDK’sı, uzaktan hata raporu veya güncelleme isteği yok. Arayüz kaynakları yereldir. Windows ve WebView2’nin kendi sistem davranışları uygulamanın denetimi dışındadır."
                />
                <PrivacyRow
                  title="Ayrı yetkiler"
                  text="Arayüz normal kullanıcı yetkisiyle çalışır. Paket motoru ayrı bir Windows hizmetidir; yerel komut kanalı kurulum sahibine sınırlandırılır."
                />
                <PrivacyRow
                  title="Doğrulanan bağımlılıklar"
                  text="WinDivert DLL ve sürücüsü sabit SHA-256 değerleriyle doğrulanır. Kurulum sürücünün Windows imzasını da kontrol eder. Paket işleme mantığı Rust’tır; üçüncü taraf sürücü ayrı bir güven sınırıdır."
                />
                <PrivacyRow
                  title="Sistem DNS’iniz sizde"
                  text="TairaDPI bu sürümde DNS, proxy, sertifika deposu veya güvenlik duvarı ayarlarınızı değiştirmez."
                />
              </section>
              <div className="honesty-note">
                <Icon name="info" />
                <div>
                  <h3>Bir VPN veya anonimlik aracı değildir.</h3>
                  <p>
                    TairaDPI IP adresinizi gizlemez, trafiğe ek şifreleme sağlamaz ve her ISS’de
                    erişim garantisi vermez. TLS güvenliği tarayıcınız ve bağlandığınız sunucu
                    tarafından sağlanır. Bu alpha sürümü sahada doğrulama gerektirir.
                  </p>
                </div>
              </div>
              <div className="about-line">
                <Mark />
                <div>
                  <strong>
                    TairaDPI <span>0.3.0 alpha</span>
                  </strong>
                  <p>Rust motoru · Tauri 2 · React · Vite</p>
                </div>
                <span>Yerel. Açık. Sizin.</span>
              </div>
            </div>
          )}
        </SpatialPage>
        <footer>
          <span>
            <span className="footer-dot" /> Bağlantınız, kendi cihazınızdan.
          </span>
          <span>
            RUST ENGINE <span className="footer-separator">/</span> WINDOWS x64
          </span>
        </footer>
      </main>
      {setup && <SetupDialog onClose={() => setSetup(false)} />}
    </div>
  );
}

function Metric({ label, value, detail }: { label: string; value: string; detail: string }) {
  return (
    <div className="metric">
      <span>{label}</span>
      <strong>{value}</strong>
      <small>{detail}</small>
    </div>
  );
}
function Toggle({
  title,
  description,
  checked,
  disabled,
  onChange,
}: {
  title: string;
  description: string;
  checked: boolean;
  disabled: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <label className={`toggle-row ${disabled ? 'unavailable' : ''}`}>
      <span>
        <strong>{title}</strong>
        <small>{description}</small>
      </span>
      <input
        type="checkbox"
        role="switch"
        aria-label={title}
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span className="switch-track" aria-hidden="true">
        <span />
      </span>
    </label>
  );
}
function PrivacyRow({ title, text }: { title: string; text: string }) {
  return (
    <div className="privacy-row">
      <span>
        <Icon name="check" size={17} />
      </span>
      <div>
        <h3>{title}</h3>
        <p>{text}</p>
      </div>
    </div>
  );
}
function EventItem({ entry }: { entry: Entry }) {
  return (
    <li className={`event ${entry.kind}`}>
      <div>
        <Icon
          name={entry.kind === 'error' ? 'info' : entry.kind === 'success' ? 'check' : 'activity'}
          size={17}
        />
      </div>
      <p>{entry.message}</p>
      <time dateTime={entry.time.toISOString()}>{entry.time.toLocaleTimeString('tr-TR')}</time>
    </li>
  );
}
function SetupDialog({ onClose }: { onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = ref.current;
    dialog?.showModal();
    return () => {
      dialog?.close();
      opener?.focus();
    };
  }, []);
  return (
    <dialog
      ref={ref}
      className="setup-dialog"
      aria-labelledby="setup-title"
      onCancel={onClose}
      onClick={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="dialog-heading">
        <span className="eyebrow">BİR KEZ KURUN. KONTROL SİZDE KALSIN.</span>
        <button
          className="icon-button"
          aria-label="Kurulum rehberini kapat"
          onClick={onClose}
          autoFocus
        >
          <Icon name="close" />
        </button>
      </div>
      <h2 id="setup-title">Yerel hizmet kurulumu</h2>
      <p>
        Arayüz normal kullanıcı olarak çalışır. Paket motorunun Windows hizmeti olarak kurulması
        için bir kez yönetici yetkisi gerekir.
      </p>
      <ol className="setup-steps">
        <li>
          <span>01</span>
          <div>
            <h3>Windows paketini çıkartın</h3>
            <p>
              TairaDPI ZIP paketini kalıcı bir klasöre çıkartın. Microsoft WebView2 Runtime gerekir.
            </p>
          </div>
        </li>
        <li>
          <span>02</span>
          <div>
            <h3>Yerel hizmeti kurun</h3>
            <p>
              Yönetici PowerShell’de, aynı Windows hesabıyla çalıştırın. Hizmet kurulur; DPI motoru
              kapalı kalır.
            </p>
            <code>pwsh -File .\install-service.ps1</code>
          </div>
        </li>
        <li>
          <span>03</span>
          <div>
            <h3>Arayüzden başlatın</h3>
            <p>TairaDPI.exe’yi normal kullanıcı olarak açın, “DPI’ı başlat” düğmesine basın.</p>
          </div>
        </li>
      </ol>
      <div className="dialog-foot">
        <Icon name="info" size={17} />
        <span>
          Kaynak koddan kurulum için önce scripts/build.ps1 çalıştırın. Ayrıntılar ve kaldırma
          adımları paketin BASLANGIC.txt dosyasında.
        </span>
      </div>
      <button className="primary-button dialog-close" onClick={onClose}>
        Anladım <Icon name="check" size={17} />
      </button>
    </dialog>
  );
}
