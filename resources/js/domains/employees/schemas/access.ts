import type { ListedEmployee } from '../types';

type Subject = Pick<ListedEmployee, 'status' | 'email_problem' | 'access'>;

/** Someone who can be sent an invitation: still here, with their own email, and not signed in yet. */
export function canGrant({ status, email_problem, access }: Subject): boolean {
    return !hasLeft(status) && !email_problem && access.state !== 'active' && access.state !== 'revoking';
}

/** Whether "select all" ticks the row. Access that was taken away is only given back on purpose. */
export function inSelectAll(employee: Subject): boolean {
    return canGrant(employee) && !['revoked', 'revoke_failed'].includes(employee.access.state);
}

/** Also while a revocation is still on its way, in case it never arrives. */
export function canRevoke({ access }: Subject): boolean {
    return ['invited', 'active', 'failed', 'revoking', 'revoke_failed'].includes(access.state);
}

/** Whether the employment is over, whoever ended it. */
export function hasLeft(status: string): boolean {
    return status === 'terminated' || status === 'resigned';
}
