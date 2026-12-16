import type { CorrectionStatus, NetworkRule, SessionStatus, Zone, SwapStatus } from '../types';

export const zoneLabels: Record<Zone, string> = {
    wib: 'WIB (UTC+7)',
    wita: 'WITA (UTC+8)',
    wit: 'WIT (UTC+9)',
};

export const networkRuleLabels: Record<NetworkRule, string> = {
    review: 'Minta alasan dan tinjau dulu',
    block: 'Tolak absennya',
};

export const sessionLabels: Record<SessionStatus, string> = {
    off: 'Libur',
    upcoming: 'Belum mulai',
    working: 'Sedang bekerja',
    present: 'Hadir',
    missing_out: 'Belum absen pulang',
    absent: 'Tanpa absen',
    in_review: 'Menunggu tinjauan',
    on_leave: 'Cuti',
    holiday: 'Hari libur',
};

/** How loudly a status asks to be looked at. */
export const sessionTones: Record<SessionStatus, 'default' | 'secondary' | 'outline' | 'destructive'> = {
    off: 'outline',
    upcoming: 'outline',
    working: 'default',
    present: 'secondary',
    missing_out: 'destructive',
    absent: 'destructive',
    in_review: 'outline',
    on_leave: 'secondary',
    holiday: 'outline',
};

export const correctionLabels: Record<CorrectionStatus, string> = {
    pending: 'Menunggu',
    approved: 'Disetujui',
    rejected: 'Ditolak',
    withdrawn: 'Ditarik',
};

export const halfLeaveLabels = { first_half: 'Cuti paruh pertama', second_half: 'Cuti paruh kedua' };

export const swapLabels: Record<SwapStatus, string> = {
    asked: 'Menunggu rekan',
    agreed: 'Menunggu atasan',
    approved: 'Disetujui',
    declined: 'Ditolak rekan',
    rejected: 'Ditolak atasan',
    cancelled: 'Dibatalkan',
};
