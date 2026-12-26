import type { FakeMode, SplitAt, SplitOrder, TuningResult } from '../bridge';

type Choice = readonly [title: string, description: string];

const later =
  'If you move to another network and the bypass stops working, you can reconfigure it in Settings.';
const retry = 'You can reconfigure it in Settings.';

export const en = {
  locale: 'en-US',
  // Service and application messages arrive in English.
  message: (message: string) => message,

  words: {
    preview: 'Preview',
    starting: 'Starting',
    stopping: 'Stopping',
    noService: 'No service',
    connecting: 'Connecting',
    error: 'Error',
    tuning: 'Tuning',
    on: 'On',
    off: 'Off',
  },
  details: {
    preview: 'The engine is controlled inside TairaDPI.exe.',
    moment: 'This takes a few seconds.',
    connecting: 'Looking for the local service.',
    faulted: 'The engine stopped; packet capture is off.',
    driver: 'The driver files could not be verified.',
    off: 'Click the mark to turn it on.',
    measuring: 'Measuring your network; 30 s at most.',
    trying: (step: number, steps: number) => `Trying method ${step} of ${steps}.`,
    justStarted: 'Just turned on',
    minutes: (minutes: number) => `On for ${minutes} min`,
    hours: (hours: number, minutes: number) => `On for ${hours} h ${minutes} min`,
  },
  rows: {
    bypass: 'Bypass',
    dns: 'DNS protection',
    method: 'Method',
    running: 'Running',
    starting: 'Starting',
    off: 'Off',
    via: (provider: string) => `Via ${provider}`,
    fallback: 'On fallback',
    unprotected: 'Unprotected',
    faulted: 'Did not start',
    auto: 'Automatic',
    manual: 'Manual',
  },
  notices: {
    service: 'TairaDPI needs its local service to work.',
    reinstall: 'You may need to reinstall the service.',
    faulted: 'The engine reported an error.',
    dnsFaulted: 'DNS protection could not start.',
    dnsUnprotected: (provider: string) =>
      `${provider} is not answering; your network’s DNS is in use.`,
    dnsFallback: (provider: string) => `${provider} is asked over unencrypted UDP.`,
    discord: 'If Discord is open, close and reopen it.',
    untuned: 'The method is not tuned to this network.',
    development: 'Development view.',
  },
  actions: {
    close: 'Close',
    ok: 'OK',
    back: 'Back',
    setup: 'Setup guide',
    restart: 'Restart',
    settings: 'Settings',
    tune: 'Tune',
    toggle: 'DPI bypass',
  },

  settings: {
    title: 'Settings',
    locked: 'The local service is not connected; settings are locked.',
    startup: 'Startup',
    autoConnect: 'Start the bypass with Windows',
    launchAtLogin: 'Start in the tray at sign-in',
    tray: 'Closing the window keeps TairaDPI running in the tray.',
    connection: 'Connection',
    language: 'Language',
    languageNotSaved: 'The language could not be saved; it will be back next time.',
    advanced: 'Advanced',
    manualProfile: 'Manual profile',
    manualOnly: 'These can be edited only with the Manual method.',
    counters: 'Counters',
    captured: 'Candidates handled',
    split: 'Packets split',
    firstSegment: 'Split in the first segment',
    reassembled: 'Handshakes reassembled',
    fakeSent: 'Fake packets sent',
    errors: 'Packet errors',
    pending: 'Waiting flows / buffer',
    events: 'Recent events',
    noEvents: 'Nothing yet.',
    clear: 'Clear the list',
    eventPrivacy: 'IP addresses, domain names and packet contents are never recorded.',
    about: 'About',
    connected: 'The local service is connected.',
    disconnected: 'The local service is not connected.',
    privacy: [
      'No traffic log, analytics or account.',
      'With DNS protection on, queries go encrypted to the provider you choose.',
      'TairaDPI is not a VPN; it does not hide your IP address.',
    ],
  },
  connection: {
    method: 'Method',
    auto: 'Automatic',
    manual: 'Manual',
    tuneNote:
      'If the bypass does not work on another network, reconfigure it. This opens short test connections to Discord, Roblox and Cloudflare and takes 30 seconds at most.',
    tune: 'Reconfigure',
    tuning: 'Reconfiguring',
    dns: 'DNS protection',
    off: 'Off',
    dnsOff: 'Queries go to your network’s DNS; poisoned answers are not corrected.',
    dnsOn: 'While on, DNS setups such as Pi-hole or NextDNS are bypassed.',
  },
  advanced: {
    splitAt: 'Split position',
    splitAtChoices: {
      record1: ['TLS header · 1 byte', 'The first byte of the first segment is sent separately.'],
      record2: [
        'TLS header · 2 bytes (recommended)',
        'The first two bytes of the first segment are sent separately.',
      ],
      sni: [
        'Middle of the SNI',
        'Splits in the middle of the server name, or after byte 2 when the name is not in the first segment.',
      ],
    } as Record<SplitAt, Choice>,
    order: 'Order',
    orderChoices: {
      normal: ['Normal order', 'The parts are sent in order.'],
      reverse: ['Reverse order', 'The later part is sent first.'],
    } as Record<SplitOrder, Choice>,
    reassembly: 'TCP reassembly',
    reassemblyNote:
      'Waits up to about 120 ms for a TLS handshake that arrives in parts. Limited to 64 flows and a 2 MiB packet buffer.',
    reassemblyCost:
      'In this mode outgoing TCP/443 data packets pass through the engine, which can cost more CPU. Handshakes that never complete are split in their first segment.',
    fakeMode: 'Fake packet method',
    fakeModeChoices: {
      off: ['Off', 'Only split the real TLS handshake. No extra packet is sent.'],
      wrong_sequence: [
        'Fake packet · sequence number',
        'Before the real handshake, send a sample ClientHello whose sequence number is outside the TCP window.',
      ],
      ttl: [
        'Fake packet · TTL fooling',
        'Give the fake packet a low TTL / IPv6 hop limit. The sequence number protection is used as well.',
      ],
      wrong_checksum: [
        'Fake packet · wrong checksum',
        'Valid sequence number, deliberately wrong TCP checksum. Relies on the far end rejecting the fake data.',
      ],
      sequence_and_checksum: [
        'Fake packet · both methods',
        'Sends two fake packets: first the checksum method, then the sequence number method. Both count toward the budget of 1024 packets/s.',
      ],
    } as Record<FakeMode, Choice>,
    ttl: 'Fake packet TTL',
    ttlNote: 'The TTL of real packets does not change.',
    hops: (value: number) => `${value} ${value === 1 ? 'hop' : 'hops'}`,
    checksumNote:
      'The checksum modes are experimental: a router that corrects the checksum can break the connection. If you see problems, turn the fake packet off.',
    fakeNote:
      'The fake content uses a fixed sample domain; the real SNI is never copied. Repeated handshakes are suppressed for 5 seconds, and the budget is 1024 packets per second. You choose the TTL yourself; the right value depends on the network path, and access is not guaranteed. Changes apply immediately while the engine runs.',
  },
  setup: {
    title: 'Setup',
    intro:
      'The interface runs as a standard user. Installing the packet engine as a Windows service needs administrator rights once.',
    steps: [
      {
        title: 'Extract the Windows package',
        text: 'Extract the TairaDPI ZIP package to a permanent folder. Microsoft WebView2 Runtime is required.',
      },
      {
        title: 'Install the local service',
        text: 'Run this in an administrator PowerShell, with the same Windows account. The service is installed; the DPI engine stays off.',
        code: 'pwsh -File .\\install-service.ps1',
      },
      {
        title: 'Start it from the interface',
        text: 'Open TairaDPI.exe as a standard user and click the logo.',
      },
    ] as readonly { title: string; text: string; code?: string }[],
    source:
      'To install from source, run scripts/build.ps1 first. Details and uninstall steps are in the package’s GETTING-STARTED.txt.',
    done: 'Got it',
  },
  tuned: {
    selected: {
      title: 'Tuning complete',
      lines: ['A method that works on this network was found and saved.', later],
    },
    slow: {
      title: 'Tuning complete',
      lines: ['The method that works on this network may delay new connections a little.', later],
    },
    not_blocked: {
      title: 'Tuning complete',
      lines: ['Discord and Roblox are not blocked on this network.', later],
    },
    not_found: {
      title: 'No working method found',
      lines: [
        'None of the methods tried got through on this network. The previous method stays in use.',
        retry,
      ],
    },
    unreachable: {
      title: 'Tuning was not possible',
      lines: [
        'The test sites could not be reached; no setting changed.',
        'Check your internet connection. Then you can reconfigure it in Settings.',
      ],
    },
    failed: {
      title: 'Tuning did not finish',
      lines: ['No setting changed.', retry],
    },
  } as Record<TuningResult, { title: string; lines: string[] }>,
};

export type Text = typeof en;
