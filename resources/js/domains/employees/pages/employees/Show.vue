<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { BanIcon, MailIcon, PencilIcon, SearchIcon, Trash2Icon, UnlinkIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import { employeeRoutes } from '../../api/routes';
import AccessBadge from '../../components/AccessBadge.vue';
import AssetCard from '../../components/AssetCard.vue';
import DocumentCard from '../../components/DocumentCard.vue';
import EmploymentCard from '../../components/EmploymentCard.vue';
import HistoryCard from '../../components/HistoryCard.vue';
import OffboardingCard from '../../components/OffboardingCard.vue';
import SignatureCard from '../../components/SignatureCard.vue';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import PersonAvatar from '@/shared/components/layout/PersonAvatar.vue';
import StatusBadge from '../../components/StatusBadge.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Textarea } from '@/shared/components/ui/textarea';
import { canGrant, canRevoke, hasLeft } from '../../schemas/access';
import { emailProblemLabels, genderLabels, identityLabels } from '../../schemas/labels';
import { formatDate } from '@/shared/lib/format';
import { useEmployeeActions } from '../../composables/useEmployeeActions';
import type {
    Access,
    Asset,
    DocumentTemplate,
    EmailProblem,
    EmployeeDocument,
    Employee,
    Employment,
    EmploymentChoices,
    HistoryEntry,
    Identity,
    InventoryAsset,
    LinkedAccount,
    OffboardingLine,
    SignatureRequest,
} from '../../types';

const props = defineProps<{
    tenant: string;
    employee: Employee;
    account: LinkedAccount | null;
    /** Who could be linked; `null` when the person may not link at all. */
    candidates: LinkedAccount[] | null;
    access: Access;
    email_problem: EmailProblem | null;
    /** Masked by the server; `null` when none were written. */
    identity: Identity | null;
    employment: Employment;
    employment_choices: EmploymentChoices;
    assets: Asset[];
    documents: EmployeeDocument[];
    history: HistoryEntry[];
    /** What could be handed over now; empty for someone who hands nothing over. */
    available_assets: InventoryAsset[];
    /** `null` while the person still works here. */
    offboarding: OffboardingLine[] | null;
    /** `null` for who may not see sensitive data. */
    signatures: { requests: SignatureRequest[]; templates: DocumentTemplate[] } | null;
    can: { create: boolean; update: boolean; delete: boolean; invite: boolean; sensitive: boolean };
}>();

/** What someone who left still has of the company's. */
const unreturned = computed(() =>
    hasLeft(props.employee.status) ? props.assets.filter((asset) => !asset.returned_on).length : 0,
);
const held = computed(() => props.assets.filter((asset) => !asset.returned_on).length);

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

const identityDetails = computed(() =>
    (Object.keys(identityLabels) as (keyof typeof identityLabels)[]).map((field) => ({
        label: identityLabels[field],
        value: props.identity?.[field],
    })),
);

const {
    removal,
    confirmingRemoval,
    destroy,
    unlinking,
    confirmingUnlink,
    unlink,
    linking,
    confirmingLink,
    link,
    granting,
    grant,
    revoking,
    confirmingRevoke,
    revoke,
} = useEmployeeActions(props.tenant, () => props.employee.id);

const removalDescription = computed(() => {
    const { full_name, employee_number } = props.employee;
    const account = props.account ? ` dan akun ${props.account.name} dilepas darinya` : '';

    const holding = held.value ? ` ${held.value} aset belum dikembalikan.` : '';

    return `${full_name} hilang dari daftar karyawan${account}. Nomor ${employee_number} tetap tercatat dan tidak bisa dipakai karyawan lain.${holding}`;
});

const chosen = ref<LinkedAccount | null>(null);

function choose(candidate: LinkedAccount) {
    linking.clearErrors();
    chosen.value = candidate;
    confirmingLink.value = true;
}

function linkChosen() {
    if (chosen.value) {
        link(chosen.value.id);
    }
}

function sameEmail(candidate: LinkedAccount): boolean {
    return props.employee.email !== null && candidate.email.toLowerCase() === props.employee.email.toLowerCase();
}

const page = usePage();
const accessError = computed(() => page.props.errors.access);
const subject = computed(() => ({
    status: props.employee.status,
    email_problem: props.email_problem,
    access: props.access,
}));
const grantable = computed(() => canGrant(subject.value));
const revocable = computed(() => canRevoke(subject.value));
const retrying = computed(() => ['revoking', 'revoke_failed'].includes(props.access.state));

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

const guide = computed(() => ({
    id: 'rincian-karyawan',
    tour: [
        { target: 'data', title: 'Data karyawan', text: 'Data pribadi dan pekerjaan orang ini.' },
        {
            target: 'kerja',
            title: 'Hubungan kerja',
            text: 'Kontrak, jabatan, dan departemen beserta tanggal berlakunya.',
        },
        {
            target: 'tidak-masuk',
            title: 'Tidak pernah masuk kerja',
            text: 'Centang bila orang ini tidak pernah datang. Kursi lowongan asalnya dibuka lagi.',
        },
        { target: 'dokumen', title: 'Dokumen', text: 'Berkas rahasia karyawan. Setiap unduhan tercatat.' },
        {
            target: 'tanda-tangan',
            title: 'Tanda tangan dokumen',
            text: 'Buat naskah dari templat, lalu kirim untuk ditandatangani.',
        },
        { target: 'aset', title: 'Aset perusahaan', text: 'Barang yang dipegang orang ini.' },
        { target: 'akses', title: 'Akses login', text: 'Apakah orang ini sudah bisa masuk ke aplikasi.' },
        {
            target: 'akun',
            title: 'Akun',
            text: 'Akun yang tertaut menentukan siapa yang melihat data ini di Profil saya.',
        },
    ],
    steps: [
        'Periksa data, dokumen, aset, hubungan kerja, identitas, dan akses login karyawan ini.',
        ...(props.can.update
            ? [
                  'Tekan Ubah untuk memperbaiki data pribadi dan pekerjaan.',
                  'Di bagian Hubungan kerja, tekan Catat perubahan untuk kontrak, jabatan, atau departemen baru beserta tanggal berlakunya.',
                  'Untuk pemutusan atau pengunduran diri orang yang tidak pernah datang bekerja, centang Tidak pernah masuk kerja agar kursi lowongan asalnya dibuka lagi.',
                  'Di bagian Aset perusahaan, catat serah terima dan pengembalian.',
              ]
            : []),
        ...(props.can.sensitive ? ['Di bagian Dokumen, unggah atau unduh berkas. Setiap unduhan tercatat.'] : []),
        ...(props.signatures
            ? [
                  props.signatures.templates.length
                      ? 'Di bagian Tanda tangan dokumen, pilih templat, tekan Buat draf, periksa isinya, lalu Tandatangani & kirim.'
                      : 'Untuk membuat dokumen yang ditandatangani, siapkan dulu naskahnya di Templat dokumen.',
              ]
            : []),
        ...(props.offboarding && props.can.update
            ? [
                  'Di bagian Penyelesaian keluar, tandai gaji terakhir, serah terima, dan masa simpan data bila sudah beres.',
              ]
            : []),
        ...(props.can.invite ? ['Di bagian Akses login, beri atau cabut akses masuk ke aplikasi.'] : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="employee.full_name"
        :description="subtitle"
        :back="{ href: employeeRoutes.list, label: 'Karyawan' }"
    >
        <template #actions>
            <Button v-if="can.update" as-child variant="outline">
                <Link :href="employeeRoutes.edit(employee.id)">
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
                <div class="flex flex-col gap-2">
                    <Label for="removal_reason">Alasan penghapusan</Label>
                    <Textarea id="removal_reason" v-model="removal.reason" rows="2" />
                    <p v-if="removal.errors.reason" class="text-sm text-destructive">{{ removal.errors.reason }}</p>
                </div>
            </ConfirmDialog>
        </template>
    </PageHeader>

    <Notice v-if="unreturned" tone="warning">
        {{ unreturned }} aset belum dikembalikan oleh karyawan yang sudah berhenti ini.
    </Notice>

    <div class="grid items-start gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Card data-tour="data">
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

        <OffboardingCard
            v-if="offboarding"
            class="lg:col-start-1"
            :tenant="tenant"
            :employee-id="employee.id"
            :lines="offboarding"
            :can-update="can.update"
        />

        <DocumentCard
            data-tour="dokumen"
            class="lg:col-start-1"
            :tenant="tenant"
            :employee-id="employee.id"
            :documents="documents"
            :can-read="can.sensitive"
        />

        <SignatureCard
            data-tour="tanda-tangan"
            v-if="signatures"
            class="lg:col-start-1"
            :tenant="tenant"
            :employee-id="employee.id"
            :requests="signatures.requests"
            :templates="signatures.templates"
        />

        <AssetCard
            data-tour="aset"
            class="lg:col-start-1"
            :tenant="tenant"
            :employee-id="employee.id"
            :assets="assets"
            :available="available_assets"
            :can-update="can.update"
        />

        <EmploymentCard
            data-tour="kerja"
            class="lg:col-start-1"
            :tenant="tenant"
            :employee-id="employee.id"
            :employment="employment"
            :documents="documents"
            :choices="employment_choices"
            :can-update="can.update"
        />

        <HistoryCard class="lg:col-start-1" :entries="history" />

        <Card class="lg:col-start-1">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Identitas dan pembayaran</h2>
                <Button v-if="can.sensitive" as-child variant="outline" size="sm">
                    <Link :href="employeeRoutes.editIdentity(employee.id)">Lihat lengkap dan ubah</Link>
                </Button>
            </CardHeader>
            <CardContent>
                <dl class="grid gap-x-8 gap-y-5 sm:grid-cols-2">
                    <div v-for="detail in identityDetails" :key="detail.label" class="flex flex-col gap-1">
                        <dt class="text-sm text-muted-foreground">{{ detail.label }}</dt>
                        <dd class="break-words tabular-nums">
                            <template v-if="detail.value">{{ detail.value }}</template>
                            <span v-else class="text-muted-foreground">Belum diisi</span>
                        </dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <div class="flex flex-col gap-6 lg:col-start-2 lg:row-span-8 lg:row-start-1">
            <Card data-tour="akses">
                <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                    <h2 class="text-base font-medium">Akses login</h2>
                    <AccessBadge :state="access.state" />
                </CardHeader>
                <CardContent class="flex flex-col gap-4">
                    <Notice v-if="accessError" tone="danger">{{ accessError }}</Notice>
                    <Notice v-if="access.message" tone="warning">{{ access.message }}</Notice>
                    <p v-if="email_problem" class="text-sm text-muted-foreground">
                        {{ emailProblemLabels[email_problem] }}: undangan baru bisa dikirim setelah email karyawan ini
                        diperbaiki.
                    </p>
                    <p v-else-if="access.state === 'invited'" class="text-sm text-muted-foreground">
                        Undangan sudah dikirim. Status menjadi Aktif setelah karyawan ini masuk ke aplikasi.
                    </p>

                    <div v-if="can.invite && (grantable || revocable)" class="flex flex-wrap gap-2">
                        <Button v-if="grantable" :disabled="granting.processing" @click="grant">
                            <MailIcon aria-hidden="true" />
                            {{ access.state === 'invited' ? 'Kirim ulang' : 'Beri akses' }}
                        </Button>
                        <ConfirmDialog
                            v-if="revocable"
                            v-model:open="confirmingRevoke"
                            title="Cabut akses login?"
                            :description="`${employee.full_name} tidak bisa lagi masuk ke aplikasi ini.`"
                            confirm-label="Cabut akses"
                            destructive
                            :processing="revoking.processing"
                            @confirm="revoke"
                        >
                            <template #trigger>
                                <Button variant="outline">
                                    <BanIcon aria-hidden="true" />
                                    {{ retrying ? 'Cabut lagi' : 'Cabut akses' }}
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </div>
                </CardContent>
            </Card>

            <Card data-tour="akun">
                <CardHeader>
                    <h2 class="text-base font-medium">Akun</h2>
                    <CardDescription>
                        Akun yang dipakai karyawan ini untuk masuk dan melihat datanya di Profil saya.
                    </CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-4">
                    <Notice v-if="linking.errors.user_id" tone="danger">{{ linking.errors.user_id }}</Notice>

                    <template v-if="account">
                        <div class="flex items-center gap-3 rounded-lg border px-3 py-2.5">
                            <PersonAvatar :name="account.name" />
                            <div class="flex min-w-0 flex-col gap-0.5">
                                <p class="truncate font-medium">{{ account.name }}</p>
                                <p class="text-sm break-all text-muted-foreground">{{ account.email }}</p>
                            </div>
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

                    <div
                        v-else-if="candidates.length === 0"
                        class="rounded-lg border border-dashed px-4 py-6 text-center"
                    >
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
                                <PersonAvatar :name="candidate.name" />
                                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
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
                        <p v-else class="text-sm text-muted-foreground">
                            Tidak ada akun yang cocok dengan "{{ term }}".
                        </p>
                    </template>
                </CardContent>
            </Card>
        </div>
    </div>

    <ConfirmDialog
        v-if="chosen"
        v-model:open="confirmingLink"
        title="Tautkan akun ini?"
        :description="`${chosen.name} (${chosen.email}) akan melihat data ${employee.full_name} di Profil saya.`"
        confirm-label="Tautkan akun"
        :processing="linking.processing"
        @confirm="linkChosen"
    />
</template>
