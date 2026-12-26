// The service, the application and the event list speak English. This is their Turkish; a
// message that is not listed here is shown as it came. `{}` stands for a part that varies.
export const messages: Readonly<Record<string, string>> = {
  'The fake packet TTL must be between 1 and 32.':
    'Sahte paket TTL değeri 1–32 arasında olmalıdır.',
  'The service settings are invalid.': 'Hizmet ayarları geçersiz.',
  'The TairaDPI service could not be reached. Check that it is installed.':
    'TairaDPI hizmetine ulaşılamadı. Hizmet kurulumunu kontrol edin.',
  'The service manager could not be reached.': 'Hizmet yöneticisine erişilemedi.',
  'The TairaDPI service is not installed.': 'TairaDPI hizmeti kurulu değil.',
  'The identity of the service could not be verified.': 'Hizmet kimliği doğrulanamadı.',
  'The IPC server could not be verified as the Windows service.':
    'IPC sunucusunun Windows hizmeti kimliği doğrulanamadı.',
  'The command could not be encoded.': 'Komut kodlanamadı.',
  'The command could not be sent.': 'Komut gönderilemedi.',
  'The answer of the service could not be read.': 'Hizmet yanıtı okunamadı.',
  'The service sent an invalid answer.': 'Geçersiz hizmet yanıtı.',
  'The versions of the service and the interface do not match.':
    'Hizmet ve arayüz sürümleri uyumsuz.',
  'The answer of the service could not be confirmed.': 'Hizmet yanıtı onaylanamadı.',
  'The service did not answer in time.': 'Hizmet yanıtı zaman aşımına uğradı.',
  'The control thread could not start.': 'Kontrol iş parçacığı başlatılamadı.',
  'The service is stopping.': 'Hizmet durduruluyor.',
  'The control queue is full. Refresh the status and try again.':
    'Kontrol kuyruğu dolu. Durumu yenileyip tekrar deneyin.',
  'The control thread has ended.': 'Kontrol iş parçacığı kapandı.',
  'The control operation did not complete.': 'Kontrol işlemi tamamlanamadı.',
  'The shutdown task of the service did not complete.': 'Hizmet kapatma görevi tamamlanamadı.',
  'The control thread ended unexpectedly.': 'Kontrol iş parçacığı beklenmedik biçimde kapandı.',
  'Choose the Automatic method to reconfigure it.':
    'Yeniden yapılandırmak için Otomatik yöntemi seçin.',
  'Tuning could not start.': 'Ayarlama başlatılamadı.',
  'The SID of the service owner is missing.': 'Hizmet sahibi SID eksik.',
  'The SID of the service owner is invalid.': 'Geçersiz hizmet sahibi SID.',
  'The service settings could not be read.': 'Hizmet ayarları okunamadı.',
  'The service settings are missing.': 'Hizmet ayarları eksik.',
  'The service settings exceed the size limit.': 'Hizmet ayarları boyut sınırını aşıyor.',
  'The settings could not be encoded.': 'Ayarlar kodlanamadı.',
  'The service settings could not be written.': 'Hizmet ayarları yazılamadı.',
  'The settings could not be saved.': 'Ayarlar kaydedilemedi.',
  'The tuning result could not be saved.': 'Ayarlama sonucu kaydedilemedi.',
  'The IPC access list could not be created.': 'IPC erişim listesi oluşturulamadı.',
  'The IPC channel could not be opened; another channel may have the same name.':
    'IPC kanalı açılamadı; aynı adlı başka bir kanal olabilir.',
  'The service folder could not be found.': 'Hizmet dizini bulunamadı.',
  'The IPC connection could not be made.': 'IPC bağlantısı kurulamadı.',
  'The thread could not start.': 'İş parçacığı başlatılamadı.',
  'DNS protection could not start: {}': 'DNS koruması başlatılamadı: {}',
  'The resolver could not start.': 'Çözümleyici başlatılamadı.',
  'The WinDivert filter is invalid.': 'WinDivert filtresi geçersiz.',
  'The WinDivert filter is invalid (position {}).': 'WinDivert filtresi geçersiz (konum {}).',
  'The packet receive event could not be created (Windows {}).':
    'Paket alma olayı oluşturulamadı (Windows {}).',
  'The signal event could not be created (Windows {}).':
    'Sinyal olayı oluşturulamadı (Windows {}).',
  'The WinDivert API version is not compatible.': 'WinDivert API sürümü uyumsuz.',
  'The checksums could not be calculated.': "Checksum'lar hesaplanamadı.",
  '{} was not found. Reinstall the service.': '{} bulunamadı. Hizmeti yeniden kurun.',
  '{} could not be read.': '{} okunamadı.',
  '{} is not a safe regular file.': '{} güvenli bir normal dosya değil.',
  '{} failed its integrity check. The engine was not started.':
    '{} bütünlük kontrolü başarısız. Motor başlatılmadı.',
  'The verified WinDivert library could not be loaded.':
    'Doğrulanmış WinDivert kütüphanesi yüklenemedi.',
  'WinDivert could not start (Windows {}). Check the driver and the rights of the service.':
    'WinDivert başlatılamadı (Windows {}). Sürücü ve hizmet yetkilerini kontrol edin.',
  'The WinDivert queue limits could not be set.': 'WinDivert kuyruk sınırları ayarlanamadı.',
  'The packet thread could not start.': 'Paket işleme iş parçacığı başlatılamadı.',
  'Packet processing failed. Capture was turned off; you can restart the engine.':
    'Paket işleme hatası. Yakalama kapatıldı; motoru yeniden başlatabilirsiniz.',
  'This window may not use the TairaDPI commands.':
    'Bu pencerenin TairaDPI komutlarına erişim izni yok.',
  'The DPI engine requires Windows 10/11 x64.': 'DPI motoru Windows 10/11 x64 gerektirir.',
  'The sign-in setting could not be read.': 'Oturum başlangıcı ayarı okunamadı.',
  'The sign-in setting could not be saved.': 'Oturum başlangıcı ayarı kaydedilemedi.',
  'The sign-in setting could not be verified.': 'Oturum başlangıcı ayarı doğrulanamadı.',
  'The language could not be saved.': 'Dil kaydedilemedi.',
  'This works only in the TairaDPI desktop app.':
    'Bu işlem TairaDPI masaüstü uygulamasında kullanılabilir.',
  'The DPI engine is running.': 'DPI motoru çalışıyor.',
  'The engine reported an error; packet capture was turned off.':
    'Motor bir hata bildirdi; paket yakalama kapatıldı.',
  'The local service is connected. The DPI engine is off.':
    'Yerel hizmet bağlı. DPI motoru kapalı.',
  'The method is being tuned to this network.': 'Yöntem bu ağa göre ayarlanıyor.',
  'Tuning complete.': 'Ayarlama tamamlandı.',
  'Tuning found nothing.': 'Ayarlama sonuç vermedi.',
  'The engine settings were saved.': 'Motor ayarları kaydedildi.',
  'The interface now starts at sign-in.': 'Arayüz oturum başlangıcına eklendi.',
  'The interface no longer starts at sign-in.': 'Arayüz oturum başlangıcından kaldırıldı.',
};

const escaped = (part: string) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const patterns = Object.entries(messages)
  .filter(([english]) => english.includes('{}'))
  .map(
    ([english, turkish]) =>
      [new RegExp(`^${english.split('{}').map(escaped).join('(.+)')}$`), turkish] as const,
  );

export function turkish(message: string): string {
  if (Object.hasOwn(messages, message)) return messages[message];
  for (const [pattern, translation] of patterns) {
    const match = pattern.exec(message);
    // The varying part can be a message of its own.
    if (match) return translation.replace('{}', () => turkish(match[1]));
  }
  return message;
}
