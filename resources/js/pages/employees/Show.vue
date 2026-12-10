<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlertIcon, PencilIcon, SearchIcon, Trash2Icon, UnlinkIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/components/ConfirmDialog.vue';
import PageHeader from '@/components/PageHeader.vue';
import StatusBadge from '@/components/StatusBadge.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { genderLabels } from '@/lib/labels';
import { formatDate } from '@/lib/utils';
import type { Employee } from '@/types';

/** A person's account in this organisation. */
type Account = {
    id: number;
    name: string;
    email: string;
};

const props = defineProps<{
    tenant: string;
    employee: Employee;
    account: Account | null;
    /** Who could be linked; `null` when the person may not link at all. */
    candidates: Account[] | null;
    can: { create: boolean; update: boolean; delete: boolean };
}>();

const subtitle = computed(() => {
    const { position, department } = props.employee;
    if (position && department) {
        return `${position} di ${department}`;
    }

    return position ?? department ?? undefined;
});

const details = computed(() => {
    const employee = props.employee;

    return [
        { label: 'Nomor karyawan', value: employee.employee_number },
        { label: 'Email', value: employee.email },
        { label: 'Telepon', value: employee.phone },
        { label: 'Tanggal lahir', value: employee.birth_date && formatDate(employee.birth_date) },
        { label: 'Jenis kelamin', value: employee.gender && genderLabels[employee.gender] },
        { label: 'Departemen', value: employee.department },
        { label: 'Jabatan', value: employee.position },
        { label: 'Tanggal masuk', value: employee.hire_date && formatDate(employee.hire_date) },
    ];
});

const removal = useForm({ tenant: props.tenant });
const confirmingRemoval = ref(false);

function destroy() {
    removal.delete(`/employees/${props.employee.id}`, {
        onFinish: () => {
            confirmingRemoval.value = false;
        },
    });
}

const removalDescription = computed(() => {
    const { full_name, employee_number } = props.employee;
    const account = props.account ? ` dan akun ${props.account.name} dilepas darinya` : '';

    return `${full_name} hilang dari daftar karyawan${account}. Nomor ${employee_number} tetap tercatat dan tidak bisa dipakai karyawan lain.`;
});

const unlinking = useForm({ tenant: props.tenant });
const confirmingUnlink = ref(false);

function unlink() {
    unlinking.delete(`/employees/${props.employee.id}/account`, {
        preserveScroll: true,
        onFinish: () => {
            confirmingUnlink.value = false;
        },
    });
}

const linking = useForm({ tenant: props.tenant, user_id: null as number | null });
const chosen = ref<Account | null>(null);
const confirmingLink = ref(false);

function choose(candidate: Account) {
    linking.clearErrors();
    chosen.value = candidate;
    confirmingLink.value = true;
}

function link() {
    if (!chosen.value) {
        return;
    }
    linking.user_id = chosen.value.id;
    linking.put(`/employees/${props.employee.id}/account`, {
        preserveScroll: true,
        onFinish: () => {
            confirmingLink.value = false;
        },
    });
}

function sameEmail(candidate: Account): boolean {
    return props.employee.email !== null && candidate.email.toLowerCase() === props.employee.email.toLowerCase();
}

const searchable = computed(() => (props.candidates?.length ?? 0) > 5);
const term = ref('');
// Someone whose email matches the record is the likely account, so they come first.
const shownCandidates = computed(() => {
    const needle = term.value.trim().toLowerCase();

    return [...(props.candidates ?? [])]
        .filter(
            (candidate) =>
                needle === '' ||
                candidate.name.toLowerCase().includes(needle) ||
                candidate.email.toLowerCase().includes(needle),
        )
        .sort((a, b) => Number(sameEmail(b)) - Number(sameEmail(a)));
});
</script>

<template>
    <PageHeader :title="employee.full_name" :description="subtitle" :back="{ href: '/employees', label: 'Karyawan' }">
        <template #actions>
            <Button v-if="can.update" as-child variant="outline">
                <Link :href="`/employees/${employee.id}/edit`">
                    <PencilIcon aria-hidden="true" />
                    Ubah
                </Link>
            </Button>
            <ConfirmDialog
                v-if="can.delete"
                v-model:open="confirmingRemoval"
                title="Hapus karyawan ini?"
                :description="removalDescription"
                confirm-label="Hapus karyawan"
                destructive
                :processing="removal.processing"
                @confirm="destroy"
            >
                <template #trigger>
                    <Button variant="destructive">
                        <Trash2Icon aria-hidden="true" />
                        Hapus
                    </Button>
                </template>
            </ConfirmDialog>
        </template>
    </PageHeader>

    <div class="grid items-start gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Card>
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Data karyawan</h2>
                <StatusBadge :status="employee.status" />
            </CardHeader>
            <CardContent>
                <dl class="grid gap-x-8 gap-y-5 sm:grid-cols-2">
                    <div v-for="detail in details" :key="detail.label" class="flex flex-col gap-1">
                        <dt class="text-sm text-muted-foreground">{{ detail.label }}</dt>
                        <dd class="break-words">
                            <template v-if="detail.value">{{ detail.value }}</template>
                            <span v-else class="text-muted-foreground">Belum diisi</span>
                        </dd>
                    </div>
                    <div class="flex flex-col gap-1 sm:col-span-2">
                        <dt class="text-sm text-muted-foreground">Alamat</dt>
                        <dd class="break-words whitespace-pre-line">
                            <template v-if="employee.address">{{ employee.address }}</template>
                            <span v-else class="text-muted-foreground">Belum diisi</span>
                        </dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Akun</h2>
                <CardDescription>
                    Akun yang dipakai karyawan ini untuk masuk dan melihat datanya di Profil saya.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <Alert v-if="linking.errors.user_id" variant="destructive">
                    <CircleAlertIcon aria-hidden="true" />
                    <AlertDescription>{{ linking.errors.user_id }}</AlertDescription>
                </Alert>

                <template v-if="account">
                    <div class="flex flex-col gap-0.5 rounded-lg border px-3 py-2.5">
                        <p class="font-medium">{{ account.name }}</p>
                        <p class="text-sm break-all text-muted-foreground">{{ account.email }}</p>
                    </div>
                    <ConfirmDialog
                        v-if="can.update"
                        v-model:open="confirmingUnlink"
                        title="Lepas akun dari karyawan ini?"
                        :description="`${account.name} tidak lagi melihat data ${employee.full_name} di Profil saya. Anda bisa menautkannya lagi nanti.`"
                        confirm-label="Lepas akun"
                        destructive
                        :processing="unlinking.processing"
                        @confirm="unlink"
                    >
                        <template #trigger>
                            <Button variant="outline" class="w-fit">
                                <UnlinkIcon aria-hidden="true" />
                                Lepas akun
                            </Button>
                        </template>
                    </ConfirmDialog>
                </template>

                <p v-else-if="candidates === null" class="text-sm text-muted-foreground">Belum tertaut ke akun.</p>

                <div v-else-if="candidates.length === 0" class="rounded-lg border border-dashed px-4 py-6 text-center">
                    <p class="text-sm font-medium">Belum tertaut, dan belum ada akun yang bisa ditautkan</p>
                    <p class="mt-1 text-sm text-muted-foreground">
                        Akun muncul di sini setelah orangnya pernah masuk ke organisasi ini dan belum tertaut ke
                        karyawan lain.
                    </p>
                </div>

                <template v-else>
                    <p class="text-sm">Belum tertaut. Pilih akun milik {{ employee.full_name }}:</p>
                    <div v-if="searchable" class="flex flex-col gap-2">
                        <Label for="cari-akun">Cari akun</Label>
                        <div class="relative">
                            <SearchIcon
                                aria-hidden="true"
                                class="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                            />
                            <Input
                                id="cari-akun"
                                v-model="term"
                                type="search"
                                class="pl-8"
                                placeholder="Nama atau email"
                                autocomplete="off"
                            />
                        </div>
                    </div>
                    <ul
                        v-if="shownCandidates.length > 0"
                        aria-label="Akun yang bisa ditautkan"
                        class="max-h-80 divide-y overflow-y-auto rounded-lg border"
                    >
                        <li
                            v-for="candidate in shownCandidates"
                            :key="candidate.id"
                            class="flex items-center justify-between gap-3 px-3 py-2.5"
                        >
                            <div class="flex min-w-0 flex-col gap-0.5">
                                <p class="truncate text-sm font-medium">{{ candidate.name }}</p>
                                <p class="truncate text-sm text-muted-foreground">{{ candidate.email }}</p>
                                <Badge v-if="sameEmail(candidate)" variant="secondary">Email sama</Badge>
                            </div>
                            <Button
                                size="sm"
                                variant="outline"
                                :aria-label="`Tautkan akun ${candidate.name}`"
                                @click="choose(candidate)"
                            >
                                Tautkan
                            </Button>
                        </li>
                    </ul>
                    <p v-else class="text-sm text-muted-foreground">Tidak ada akun yang cocok dengan "{{ term }}".</p>
                </template>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        v-if="chosen"
        v-model:open="confirmingLink"
        title="Tautkan akun ini?"
        :description="`${chosen.name} (${chosen.email}) akan melihat data ${employee.full_name} di Profil saya.`"
        confirm-label="Tautkan akun"
        :processing="linking.processing"
        @confirm="link"
    />
</template>
