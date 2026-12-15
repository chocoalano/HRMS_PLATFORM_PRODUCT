/** Punches kept on the device until they can be sent. Pictures need IndexedDB, not localStorage. */
export type KeptPunch = {
    key: string;
    /** Whose it is, so that another account on the same device never sends it. */
    owner: string;
    tenant: string;
    direction: 'in' | 'out';
    latitude: number;
    longitude: number;
    accuracy: number;
    selfie: Blob;
    reason: string;
    device_at: string;
    error: string | null;
};

export type PunchStore = {
    all(): Promise<KeptPunch[]>;
    put(punch: KeptPunch): Promise<void>;
    remove(key: string): Promise<void>;
};

const DATABASE = 'absensi';
const TABLE = 'punches';

function open(): Promise<IDBDatabase> {
    return new Promise((resolve, reject) => {
        const request = indexedDB.open(DATABASE, 1);
        request.onupgradeneeded = () => request.result.createObjectStore(TABLE, { keyPath: 'key' });
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error ?? new Error('Penyimpanan perangkat tidak bisa dibuka.'));
    });
}

async function run<T>(mode: IDBTransactionMode, work: (table: IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const database = await open();

    return new Promise((resolve, reject) => {
        const transaction = database.transaction(TABLE, mode);
        const request = work(transaction.objectStore(TABLE));
        transaction.oncomplete = () => {
            database.close();
            resolve(request.result);
        };
        transaction.onerror = () => {
            database.close();
            reject(transaction.error ?? new Error('Absen tidak bisa disimpan di perangkat.'));
        };
    });
}

export const deviceStore: PunchStore = {
    all: () => run('readonly', (table) => table.getAll() as IDBRequest<KeptPunch[]>),
    put: async (punch) => {
        await run('readwrite', (table) => table.put(punch));
    },
    remove: async (key) => {
        await run('readwrite', (table) => table.delete(key));
    },
};
