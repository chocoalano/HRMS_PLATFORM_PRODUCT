import type {
    DeadLetterSource,
    DeliveryStatus,
    EventClass,
    HealthStatus,
    IncidentStatus,
    IncidentStep,
    ReaderProvider,
    ReferenceKind,
    SandboxReading,
    Severity,
} from '../types';

/** Taken by the receiver is not acknowledged by Finance: the words keep the two apart. */
export const deliveryLabels: Record<DeliveryStatus, string> = {
    pending: 'Menunggu dikirim',
    accepted: 'Diterima penerima',
    failed: 'Gagal terkirim',
    cancelled: 'Dibatalkan',
    discarded: 'Dibuang',
};

export const deliveryTones: Record<DeliveryStatus, 'default' | 'secondary' | 'destructive' | 'outline'> = {
    pending: 'secondary',
    accepted: 'default',
    failed: 'destructive',
    cancelled: 'outline',
    discarded: 'outline',
};

/** The shortest secret the server takes. */
export const SECRET_MIN = 24;

/** A secret made on this computer from the browser's random numbers: 40 letters and digits. */
export function randomSecret(
    random: (bytes: Uint8Array) => Uint8Array = (bytes) => crypto.getRandomValues(bytes),
): string {
    const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789';
    const bytes = random(new Uint8Array(40));

    return Array.from(bytes, (byte) => alphabet[byte % alphabet.length]).join('');
}

/** What the last test of the endpoint came to, for the person who asks if it works. */
export function testSummary(status: number | null, at: string | null): string {
    if (at === null) return 'Belum pernah diuji.';
    if (status === null) return 'Uji terakhir gagal: penerima tidak terjangkau.';

    return status >= 200 && status < 300
        ? `Uji terakhir berhasil (HTTP ${status}).`
        : `Uji terakhir ditolak penerima (HTTP ${status}).`;
}

export const readerProviderLabels: Record<ReaderProvider, string> = {
    sandbox: 'Uji coba (tidak mengirim apa pun)',
    http_v1: 'Layanan sendiri (http_v1)',
};

export const sandboxLabels: Record<SandboxReading, string> = {
    read: 'Terbaca',
    empty: 'Tidak ada yang terbaca',
    failed: 'Gagal',
};

/** What the reader is doing now, in a line. */
export function readerSummary(reader: { enabled: boolean; provider: ReaderProvider }): string {
    if (!reader.enabled) return 'Mati. Berkas struk tidak dikirim ke mana pun.';

    return reader.provider === 'sandbox'
        ? 'Menyala dengan penyedia uji coba. Berkas tidak keluar dari aplikasi.'
        : 'Menyala. Berkas struk dikirim ke layanan pembaca milik perusahaan saat karyawan menekan Baca struk.';
}

export const eventClassLabels: Record<EventClass, string> = {
    operational: 'Operasional',
    personal: 'Data pribadi',
    financial: 'Keuangan',
};

export const eventClassTones: Record<EventClass, 'default' | 'secondary' | 'destructive' | 'outline'> = {
    operational: 'outline',
    personal: 'secondary',
    financial: 'destructive',
};

export const sourceLabels: Record<DeadLetterSource, string> = {
    outbox: 'Outbox platform',
    webhook: 'Webhook keluar',
    accounting: 'Kiriman akuntansi',
    inbox: 'Webhook masuk',
    notification: 'Email notifikasi',
};

export const sourceHints: Record<DeadLetterSource, string> = {
    outbox: 'Event yang gagal diteruskan ke webhook platform.',
    webhook: 'Pengiriman ke penerima langganan yang gagal setelah enam percobaan.',
    accounting: 'Serah-terima periode payroll ke sistem akuntansi yang gagal.',
    inbox: 'Laporan masuk (e-sign) yang gagal diterapkan setelah lima percobaan.',
    notification: 'Email notifikasi yang ditolak penyedia email.',
};

export const healthLabels: Record<HealthStatus, string> = {
    healthy: 'Sehat',
    degraded: 'Menurun',
    failed: 'Gagal',
    not_configured: 'Belum dikonfigurasi',
    managed: 'Dikelola platform',
};

export const healthTones: Record<HealthStatus, 'default' | 'secondary' | 'destructive' | 'outline'> = {
    healthy: 'default',
    degraded: 'secondary',
    failed: 'destructive',
    not_configured: 'outline',
    managed: 'outline',
};

/** What HRMS counts of a connection it does not run, named as the server names it. */
export const knownLabels: Record<string, string> = {
    suspended: 'Akun ditangguhkan',
    deleted: 'Akun dihapus',
};

/** What each severity means. The one table the incident page and the form of an incident both read; it says nothing of time. */
export const severityMeanings: Record<Severity, string> = {
    S1: 'Layanan mati total',
    S2: 'Fungsi utama terganggu',
    S3: 'Sebagian fungsi terganggu',
    S4: 'Gangguan kecil',
};

export const severityChoices: { value: Severity; label: string }[] = (Object.keys(severityMeanings) as Severity[]).map(
    (value) => ({ value, label: `${value}: ${severityMeanings[value]}` }),
);

export const incidentStatusLabels: Record<IncidentStatus, string> = {
    open: 'Terbuka',
    acknowledged: 'Diakui',
    mitigated: 'Dimitigasi',
    resolved: 'Selesai',
};

export const incidentStatusTones: Record<IncidentStatus, 'default' | 'secondary' | 'destructive' | 'outline'> = {
    open: 'destructive',
    acknowledged: 'secondary',
    mitigated: 'secondary',
    resolved: 'outline',
};

export const referenceKindLabels: Record<ReferenceKind, string> = {
    delivery: 'Pengiriman',
    event: 'Event',
    run: 'Rekonsiliasi',
    subscription: 'Langganan',
};

export const stepLabels: Record<IncidentStep, string> = {
    acknowledge: 'Akui',
    mitigate: 'Mitigasi',
    resolve: 'Selesaikan',
};

export const stepHints: Record<IncidentStep, string> = {
    acknowledge: 'Menandai bahwa seseorang sudah menangani insiden ini.',
    mitigate: 'Menahan dampaknya selagi penyebabnya dicari. Tulis apa yang dilakukan.',
    resolve: 'Menutup insiden. Tulis apa yang mengakhirinya.',
};

/** A length of time, in the biggest unit that fits whole. */
export function durationText(seconds: number): string {
    if (seconds < 60) return 'kurang dari semenit';
    if (seconds < 3600) return `${Math.floor(seconds / 60)} menit`;
    if (seconds < 86400) return `${Math.floor(seconds / 3600)} jam`;

    return `${Math.floor(seconds / 86400)} hari`;
}
