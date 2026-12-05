import type { RefObject } from 'react';
import { Sheet } from './Sheet';

export function SetupSheet({
  onClose,
  fallbackFocus,
}: {
  onClose: () => void;
  fallbackFocus?: RefObject<HTMLElement | null>;
}) {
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
