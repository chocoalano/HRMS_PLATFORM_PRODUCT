export type Fix = { latitude: number; longitude: number; accuracy: number };

/** Asks the device where it is, saying in Indonesian why it can't when it can't. */
export function locate(): Promise<Fix> {
    return new Promise((resolve, reject) => {
        if (!('geolocation' in navigator)) {
            reject(new Error('Browser ini tidak bisa membaca lokasi.'));
            return;
        }
        navigator.geolocation.getCurrentPosition(
            ({ coords }) =>
                resolve({ latitude: coords.latitude, longitude: coords.longitude, accuracy: coords.accuracy }),
            (error) =>
                reject(
                    new Error(
                        error.code === 1
                            ? 'Izin lokasi ditolak. Izinkan lokasi untuk situs ini di pengaturan browser.'
                            : 'Lokasi belum bisa dibaca. Pastikan GPS aktif lalu coba lagi.',
                    ),
                ),
            { enableHighAccuracy: true, timeout: 15_000, maximumAge: 0 },
        );
    });
}
