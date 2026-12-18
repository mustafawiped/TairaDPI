import type { RefObject } from 'react';
import { linux as linuxBuild } from './platform';
import { Sheet } from './Sheet';

export function SetupSheet({
  onClose,
  fallbackFocus,
  linux = linuxBuild,
}: {
  onClose: () => void;
  fallbackFocus?: RefObject<HTMLElement | null>;
  linux?: boolean;
}) {
  if (linux) return <LinuxSetup onClose={onClose} fallbackFocus={fallbackFocus} />;
  return (
    <Sheet title="Kurulum" onClose={onClose} fallbackFocus={fallbackFocus}>
      <p>
        Arayüz normal kullanıcı olarak çalışır. Paket motorunun Windows hizmeti olarak kurulması
        için bir kez yönetici yetkisi gerekir.
      </p>
      <ol className="steps">
        <li>
          <strong>Windows paketini çıkart</strong>
          <p>
            TairaDPI ZIP paketini kalıcı bir klasöre çıkart. Microsoft WebView2 Runtime gerekir.
          </p>
        </li>
        <li>
          <strong>Yerel hizmeti kur</strong>
          <p>
            Yönetici PowerShell’de, aynı Windows hesabıyla çalıştır. Hizmet kurulur; DPI motoru
            kapalı kalır.
          </p>
          <code>pwsh -File .\install-service.ps1</code>
        </li>
        <li>
          <strong>Arayüzden başlat</strong>
          <p>TairaDPI.exe’yi normal kullanıcı olarak aç ve logoya tıkla.</p>
        </li>
      </ol>
      <p className="note">
        Kaynak koddan kurulum için önce scripts/build.ps1 çalıştır. Ayrıntılar ve kaldırma adımları
        paketin BASLANGIC.txt dosyasında.
      </p>
      <button type="button" className="button" onClick={onClose}>
        Anladım
      </button>
    </Sheet>
  );
}

function LinuxSetup({
  onClose,
  fallbackFocus,
}: {
  onClose: () => void;
  fallbackFocus?: RefObject<HTMLElement | null>;
}) {
  return (
    <Sheet title="Kurulum" onClose={onClose} fallbackFocus={fallbackFocus}>
      <p>
        Arayüz normal kullanıcı olarak çalışır. Paket motorunun systemd hizmeti olarak kurulması
        için bir kez root yetkisi gerekir.
      </p>
      <ol className="steps">
        <li>
          <strong>Linux paketini çıkart</strong>
          <p>TairaDPI Linux paketini bir klasöre çıkart. WebKitGTK 4.1 gerekir.</p>
        </li>
        <li>
          <strong>Yerel hizmeti kur</strong>
          <p>
            Paket klasöründe, arayüzü kullanacağın hesapla terminal aç ve çalıştır. Hizmet kurulur;
            DPI motoru kapalı kalır.
          </p>
          <code>sudo ./install.sh</code>
        </li>
        <li>
          <strong>Arayüzden başlat</strong>
          <p>Uygulama menüsünden TairaDPI’ı normal kullanıcı olarak aç ve logoya tıkla.</p>
        </li>
      </ol>
      <p className="note">
        Kaynak koddan kurulum için önce scripts/linux/build.sh çalıştır. Ayrıntılar ve kaldırma
        adımları paketin BASLANGIC.txt dosyasında.
      </p>
      <button type="button" className="button" onClick={onClose}>
        Anladım
      </button>
    </Sheet>
  );
}
