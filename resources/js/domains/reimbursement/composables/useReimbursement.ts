import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { typedRupiah } from '@/shared/lib/format';
import { reimbursementRoutes } from '../api/routes';
import type { Category, ReceiptReading } from '../types';

/** Asking for reimbursement, and taking a claim back. */
export function useClaim(tenant: string) {
    const form = useForm({
        tenant,
        category_id: '',
        amount: '',
        expense_date: '',
        description: '',
        receipt: null as File | null,
    });

    function ask() {
        form.transform((data) => ({ ...data, amount: typedRupiah(data.amount) })).post(reimbursementRoutes.claims, {
            preserveScroll: true,
            onSuccess: () => form.reset(),
        });
    }

    const removal = useForm({ tenant });
    const cancelling = ref<number | null>(null);

    function cancel(id: number) {
        removal.delete(reimbursementRoutes.claim(id), {
            preserveScroll: true,
            onFinish: () => {
                cancelling.value = null;
            },
        });
    }

    return { form, ask, removal, cancelling, cancel };
}

/**
 * Having a receipt read for the form. What comes back is a proposal, kept here until the person uses it
 * or sets it aside; it is never put into the form by itself.
 */
export function useReading(tenant: string, chosen: () => File | null) {
    const form = useForm({ tenant, receipt: null as File | null });
    const reading = ref<ReceiptReading | null>(null);

    function read() {
        reading.value = null;
        form.receipt = chosen();
        form.post(reimbursementRoutes.receiptReadings, {
            preserveScroll: true,
            preserveState: true,
            forceFormData: true,
            onSuccess: (page) => {
                reading.value = page.flash.receipt_reading ?? null;
            },
        });
    }

    return { form, reading, read, dismiss: () => (reading.value = null) };
}

/** Marking an approved claim as paid outside payroll. */
export function usePayment(tenant: string) {
    const form = useForm({ tenant, reference: '' });
    const paying = ref<number | null>(null);

    function pay(id: number) {
        form.post(reimbursementRoutes.payment(id), {
            preserveScroll: true,
            onSuccess: () => {
                form.reset();
                paying.value = null;
            },
        });
    }

    return { form, paying, pay };
}

/** The kinds of expense and their limits. */
export function useCategories(tenant: string) {
    const blank = {
        tenant,
        name: '',
        per_claim: '',
        per_month: '',
        per_year: '',
        needs_receipt: false,
        taxable: false,
        min_service_months: '0',
    };
    const form = useForm({ ...blank });
    const editing = ref<number | null>(null);

    const amount = (value: number | null) => (value === null ? '' : String(value));

    function edit(category: Category) {
        editing.value = category.id;
        form.clearErrors();
        form.name = category.name;
        form.per_claim = amount(category.per_claim);
        form.per_month = amount(category.per_month);
        form.per_year = amount(category.per_year);
        form.needs_receipt = category.needs_receipt;
        form.taxable = category.taxable;
        form.min_service_months = String(category.min_service_months);
    }

    function stop() {
        editing.value = null;
        form.reset();
        form.clearErrors();
    }

    function save() {
        // A limit left empty is not sent, so that it stays without one.
        const send = form.transform(
            (data) =>
                Object.fromEntries(
                    Object.entries({
                        ...data,
                        per_claim: typedRupiah(data.per_claim),
                        per_month: typedRupiah(data.per_month),
                        per_year: typedRupiah(data.per_year),
                    }).filter(([, value]) => value !== ''),
                ) as typeof data,
        );
        const options = { preserveScroll: true, onSuccess: stop };
        if (editing.value === null) {
            send.post(reimbursementRoutes.categories, options);
        } else {
            send.put(reimbursementRoutes.category(editing.value), options);
        }
    }

    const removal = useForm({ tenant });
    const archiving = ref<number | null>(null);

    function archive(id: number) {
        removal.delete(reimbursementRoutes.category(id), {
            preserveScroll: true,
            onFinish: () => {
                archiving.value = null;
            },
        });
    }

    return { form, editing, edit, stop, save, removal, archiving, archive };
}
