import { describe, expect, it } from 'vite-plus/test';

import { canGrant, canRevoke, inSelectAll } from '../schemas/access';
import type { AccessState, ListedEmployee } from '../types';

function row(state: AccessState, over: Partial<ListedEmployee> = {}): ListedEmployee {
    return {
        status: 'active',
        email_problem: null,
        access: { state, message: null },
        ...over,
    } as ListedEmployee;
}

describe('select all', () => {
    it('takes those who can still be invited', () => {
        expect((['none', 'invited', 'failed'] as const).every((state) => inSelectAll(row(state)))).toBe(true);
    });

    it('never restores access that was taken away', () => {
        expect((['revoked', 'revoke_failed', 'revoking'] as const).some((state) => inSelectAll(row(state)))).toBe(
            false,
        );
    });

    it('leaves out those who left or have no usable email', () => {
        expect(inSelectAll(row('none', { status: 'terminated' }))).toBe(false);
        expect(inSelectAll(row('none', { email_problem: 'duplicate' }))).toBe(false);
    });
});

describe('one employee', () => {
    it('can be given access back one at a time', () => {
        expect(canGrant(row('revoked'))).toBe(true);
        expect(canGrant(row('revoke_failed'))).toBe(true);
        expect(canGrant(row('revoking'))).toBe(false);
        expect(canGrant(row('active'))).toBe(false);
    });

    it('can be revoked again while a revocation has not gone through', () => {
        expect(
            (['invited', 'active', 'failed', 'revoking', 'revoke_failed'] as const).every((state) =>
                canRevoke(row(state)),
            ),
        ).toBe(true);
        expect((['none', 'revoked'] as const).some((state) => canRevoke(row(state)))).toBe(false);
    });
});
