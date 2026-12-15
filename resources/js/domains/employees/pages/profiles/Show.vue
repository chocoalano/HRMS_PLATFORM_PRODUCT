<script setup lang="ts">
import { employeeRoutes } from '../../api/routes';
import { Link, useForm, usePage } from '@inertiajs/vue3';
import { UserRoundXIcon } from '@lucide/vue';
import { computed } from 'vue';

import StartingActions from '@/shared/components/feedback/StartingActions.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import AssetList from '../../components/AssetList.vue';
import DocumentList from '../../components/DocumentList.vue';
import ProfileChanges from '../../components/ProfileChanges.vue';
import SignatureBadge from '../../components/SignatureBadge.vue';
import StatusBadge from '../../components/StatusBadge.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { genderLabels } from '../../schemas/labels';
import { formatDate } from '@/shared/lib/format';
import type { Asset, Employee, EmployeeDocument, Identity, OwnChange, SignatureRequest } from '../../types';

/** The person's own record: no ids, nothing internal. */
type Profile = Omit<Employee, 'id' | 'user_id' | 'created_at' | 'updated_at'>;

const props = defineProps<{
    tenant: string;
    /** `null` while the account is not linked to an employee of this organisation. */
    employee: Profile | null;
    can_update: boolean;
    assets: Asset[];
    documents: EmployeeDocument[];
    /** What the person was asked to sign, newest first. */
    signatures?: SignatureRequest[];
    /** The person's numbers, masked. */
    identity?: Identity | null;
    changes?: OwnChange[];
}>();

const waits = (request: SignatureRequest) => request.state === 'sent' || request.state === 'viewed';

const page = usePage();
const { can } = useWorkspace();
const addSelf = computed(() =>
    can('employees.create') ? { label: 'Tambah data saya', href: employeeRoutes.create } : null,
);
const tenantName = computed(() => page.props.auth.tenant?.name ?? 'organisasi ini');

const details = computed(() => {
    const employee = props.employee;
    if (!employee) {
        return [];
    }
    const rows = [
        { label: 'Nomor karyawan', value: employee.employee_number },
        { label: 'Nama lengkap', value: employee.full_name },
        { label: 'Email', value: employee.email },
        { label: 'Tanggal lahir', value: employee.birth_date && formatDate(employee.birth_date) },
        { label: 'Jenis kelamin', value: employee.gender && genderLabels[employee.gender] },
        { label: 'Departemen', value: employee.department },
        { label: 'Jabatan', value: employee.position },
        { label: 'Tanggal masuk', value: employee.hire_date && formatDate(employee.hire_date) },
    ];
    // Someone who may change phone and address finds them in the form instead.
    if (!props.can_update) {
        rows.push({ label: 'Telepon', value: employee.phone }, { label: 'Alamat', value: employee.address });
    }

    return rows;
});

const form = useForm({
    tenant: props.tenant,
    phone: props.employee?.phone ?? '',
    address: props.employee?.address ?? '',
});

function submit() {
    form.put(employeeRoutes.profile, { preserveScroll: true });
}

const guide = computed(() => ({
    id: 'profil',
    tour: [
        {
            target: 'tautkan',
            title: 'Belum bisa dipakai',
            text: 'Akun perlu tertaut ke data karyawan dulu. Tombol ini membawa Anda ke langkahnya.',
        },
        {
            target: 'data',
            title: 'Data Anda',
            text: 'Data kepegawaian Anda.',
        },
        {
            target: 'pribadi',
            title: 'Data pribadi dan rekening',
            text: props.can_update
                ? 'Ada yang keliru atau berubah? Ajukan di sini; HR memeriksanya lebih dulu.'
                : 'Nomor identitas dan rekening yang tercatat atas nama Anda.',
        },
        {
            target: 'tanda-tangan',
            title: 'Untuk ditandatangani',
            text: 'Dokumen yang menunggu Anda baca dan tanda tangani.',
        },
        { target: 'kontak', title: 'Kontak', text: 'Telepon dan alamat Anda bisa diperbarui di sini.' },
        { target: 'dokumen', title: 'Dokumen saya', text: 'Unduh dokumen Anda.' },
        { target: 'aset', title: 'Aset yang Anda pegang', text: 'Barang perusahaan yang tercatat atas nama Anda.' },
    ],
    steps: [
        'Periksa data kepegawaian Anda.',
        ...(props.can_update
            ? [
                  props.changes?.some((change) => change.status === 'pending')
                      ? 'Pengajuan Anda sedang diperiksa HR; batalkan dari riwayatnya bila perlu.'
                      : 'Untuk nama, data identitas, atau rekening, tekan Ajukan perubahan dan lampirkan buktinya.',
                  'Perbarui telepon dan alamat di bagian Kontak, lalu tekan Simpan perubahan.',
              ]
            : ['Bila ada yang keliru, minta bagian HR memperbaikinya.']),
        'Unduh dokumen Anda di bagian Dokumen saya dan lihat aset yang Anda pegang.',
        ...(props.signatures?.length ? ['Di bagian Dokumen untuk ditandatangani, tekan Baca dan tanda tangani.'] : []),
    ],
}));
</script>

<template>
    <PageHeader title="Profil saya" :description="`Data karyawan Anda di ${tenantName}.`" :guide="guide" />

    <Card v-if="!employee" class="max-w-2xl">
        <CardContent class="flex flex-col items-start gap-3 sm:flex-row">
            <UserRoundXIcon aria-hidden="true" class="size-6 shrink-0 text-muted-foreground" />
            <div class="flex flex-col gap-1">
                <h2 class="font-medium">Akun Anda belum tertaut ke data karyawan</h2>
                <p v-if="addSelf" class="text-sm text-muted-foreground">
                    Tambahkan data Anda dengan email
                    <span class="font-medium text-foreground">{{ page.props.auth.user?.email }}</span>
                    atau tautkan akun ini bila datanya sudah ada.
                </p>
                <p v-else class="text-sm text-muted-foreground">
                    Minta bagian HR di {{ tenantName }} menautkan akun
                    <span class="font-medium text-foreground">{{ page.props.auth.user?.email }}</span>
                    ke data karyawan Anda. Setelah itu, data Anda tampil di sini.
                </p>
                <StartingActions data-tour="tautkan" :action="addSelf" class="mt-2" />
            </div>
        </CardContent>
    </Card>

    <div v-else class="grid items-start gap-6 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card data-tour="data">
            <CardHeader class="flex flex-wrap items-start justify-between gap-2">
                <div class="flex flex-col gap-1">
                    <h2 class="text-base font-medium">Data karyawan</h2>
                    <CardDescription>Perubahan data ini diputuskan bagian HR.</CardDescription>
                </div>
                <StatusBadge :status="employee.status" />
            </CardHeader>
            <CardContent>
                <dl class="grid gap-x-8 gap-y-5 sm:grid-cols-2">
                    <div v-for="detail in details" :key="detail.label" class="flex flex-col gap-1">
                        <dt class="text-sm text-muted-foreground">{{ detail.label }}</dt>
                        <dd class="break-words whitespace-pre-line">
                            <template v-if="detail.value">{{ detail.value }}</template>
                            <span v-else class="text-muted-foreground">Belum diisi</span>
                        </dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <ProfileChanges
            data-tour="pribadi"
            class="lg:col-start-1"
            :tenant="tenant"
            :identity="identity ?? null"
            :can_update="can_update"
            :changes="changes ?? []"
        />

        <Card data-tour="tanda-tangan" v-if="signatures?.length" class="lg:col-start-1">
            <CardHeader>
                <h2 class="text-base font-medium">Dokumen untuk ditandatangani</h2>
            </CardHeader>
            <CardContent>
                <ul class="flex flex-col divide-y">
                    <li
                        v-for="request in signatures"
                        :key="request.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0 last:pb-0"
                    >
                        <div class="flex min-w-0 flex-wrap items-center gap-2">
                            <p class="text-sm font-medium break-words">{{ request.title }}</p>
                            <SignatureBadge :state="request.state" />
                        </div>
                        <Button as-child :variant="waits(request) ? 'default' : 'outline'" size="sm">
                            <Link :href="employeeRoutes.ownSignatureRequest(request.id)">
                                {{ waits(request) ? 'Baca dan tanda tangani' : 'Lihat' }}
                            </Link>
                        </Button>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="dokumen" class="lg:col-start-1">
            <CardHeader>
                <h2 class="text-base font-medium">Dokumen saya</h2>
            </CardHeader>
            <CardContent>
                <DocumentList :documents="documents">
                    <template #actions="{ document }">
                        <Button as-child variant="outline" size="sm">
                            <a :href="employeeRoutes.ownDocument(document.id)">Unduh</a>
                        </Button>
                    </template>
                </DocumentList>
            </CardContent>
        </Card>

        <Card data-tour="aset" class="lg:col-start-1">
            <CardHeader>
                <h2 class="text-base font-medium">Aset dari perusahaan</h2>
            </CardHeader>
            <CardContent>
                <AssetList :assets="assets" />
            </CardContent>
        </Card>

        <Card data-tour="kontak" v-if="can_update" class="lg:col-start-2 lg:row-span-5 lg:row-start-1">
            <CardHeader>
                <h2 class="text-base font-medium">Kontak</h2>
                <CardDescription>Perbarui telepon dan alamat Anda bila berubah.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-5" @submit.prevent="submit">
                    <FormField id="phone" v-slot="field" label="Telepon" :error="form.errors.phone">
                        <Input
                            id="phone"
                            v-model="form.phone"
                            name="phone"
                            type="tel"
                            autocomplete="tel"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="address" v-slot="field" label="Alamat" :error="form.errors.address">
                        <Textarea
                            id="address"
                            v-model="form.address"
                            name="address"
                            rows="4"
                            autocomplete="street-address"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        {{ form.processing ? 'Menyimpan…' : 'Simpan perubahan' }}
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>
</template>
