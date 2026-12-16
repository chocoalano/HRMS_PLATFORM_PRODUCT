import type { DeliveryStatus, ReaderProvider, SandboxReading } from '../types';

/** Taken by the receiver is not acknowledged by Finance: the words keep the two apart. */
export const deliveryLabels: Record<DeliveryStatus, string> = {
    pending: 'Menunggu dikirim',
    accepted: 'Diterima penerima',
    failed: 'Gagal terkirim',
    cancelled: 'Dibatalkan',
};

export const deliveryTones: Record<DeliveryStatus, 'default' | 'secondary' | 'destructive' | 'outline'> = {
    pending: 'secondary',
    accepted: 'default',
    failed: 'destructive',
    cancelled: 'outline',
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
