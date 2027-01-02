import { describe, expect, it } from 'vite-plus/test';

import { roleDescriptions } from './labels';

/** Each clause of a role's description stands for a permission in `DEFAULT_ROLES` (`src/shared/auth/access.rs`). */
describe('what each role is said to hold', () => {
    it('says HR staff decide reimbursement claims and set the notification emails', () => {
        expect(roleDescriptions.hr_officer).toContain('memutuskan klaim reimbursement');
        expect(roleDescriptions.hr_officer).toContain('mengatur email notifikasi');
    });

    it('says the HR manager also keeps cash advances, the statutory rates and tax data, and courses', () => {
        expect(roleDescriptions.hr_manager).toContain('mengatur kasbon');
        expect(roleDescriptions.hr_manager).toContain('tarif BPJS dan PPh 21');
        expect(roleDescriptions.hr_manager).toContain('data pajak karyawan');
        expect(roleDescriptions.hr_manager).toContain('kursus');
    });
});
