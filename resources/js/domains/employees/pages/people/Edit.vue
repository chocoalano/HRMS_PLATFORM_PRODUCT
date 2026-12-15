<script setup lang="ts">
import { Link, useForm, usePage } from '@inertiajs/vue3';

import Notice from '@/shared/components/feedback/Notice.vue';
import { employeeRoutes } from '../../api/routes';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { Spinner } from '@/shared/components/ui/spinner';
import { permissionLabels, roleDescriptions, roleLabels } from '@/shared/lib/labels';
import type { Permission, Role } from '@/shared/types';

const props = withDefaults(
    defineProps<{
        tenant: string;
        person: { id: number; name: string; email: string };
        /** The roles the person holds now. */
        roles: Role[];
        /** The permissions given to the person directly, besides their roles. */
        permissions: Permission[];
        available_roles: Role[];
        available_permissions: Permission[];
        /** The branches the company has. */
        branches?: { id: number; name: string }[];
        /** The branches the person is limited to; none means no limit. */
        limited_to?: number[];
    }>(),
    { branches: () => [], limited_to: () => [] },
);

const page = usePage();

const form = useForm({
    tenant: props.tenant,
    roles: [...props.roles],
    permissions: [...props.permissions],
});

function setRole(role: Role, checked: boolean | 'indeterminate') {
    form.roles = checked === true ? [...form.roles, role] : form.roles.filter((name) => name !== role);
}

function setPermission(permission: Permission, checked: boolean | 'indeterminate') {
    form.permissions =
        checked === true ? [...form.permissions, permission] : form.permissions.filter((name) => name !== permission);
}

/** Only a platform administrator may give or take who manages permissions; the server holds to that too. */
function locked(permission: Permission): boolean {
    return permission === 'permissions.manage' && !page.props.auth.is_admin;
}

const limit = useForm({
    tenant: props.tenant,
    branch_ids: [...props.limited_to],
});

function setBranch(id: number, checked: boolean | 'indeterminate') {
    limit.branch_ids = checked === true ? [...limit.branch_ids, id] : limit.branch_ids.filter((one) => one !== id);
}

function submitLimit() {
    limit.put(employeeRoutes.personBranches(props.person.id), { preserveScroll: true });
}

function submit() {
    form.put(employeeRoutes.person(props.person.id), { preserveScroll: 'errors' });
}

const guide = {
    id: 'akses-orang',
    tour: [
        {
            target: 'peran',
            title: 'Peran',
            text: 'Satu peran memberi sekumpulan izin. Pilih yang sesuai pekerjaannya.',
        },
        { target: 'izin', title: 'Izin langsung', text: 'Tambahan di luar peran, hanya bila peran belum mencukupi.' },
        { target: 'simpan', title: 'Simpan', text: 'Perubahan baru berlaku setelah disimpan.' },
        {
            target: 'cabang',
            title: 'Batas cabang',
            text: 'Batasi orang ini ke cabang tertentu. Disimpan dengan tombolnya sendiri.',
        },
    ],
    steps: [
        'Centang satu atau beberapa peran yang sesuai dengan pekerjaan orang ini.',
        'Tambahkan izin langsung hanya bila peran belum mencukupi.',
        'Tekan tombol simpan di bawah agar perubahan berlaku.',
        'Untuk HR atau atasan per cabang, centang cabangnya di Batas cabang lalu simpan batasnya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="person.name"
        :head-title="`Akses ${person.name}`"
        :description="person.email"
        :back="{ href: employeeRoutes.people, label: 'Izin' }"
    />

    <form novalidate class="flex max-w-3xl flex-col gap-6" @submit.prevent="submit">
        <Notice v-if="form.hasErrors" tone="danger" title="Akses belum disimpan">
            Perbaiki pilihan yang ditandai di bawah, lalu simpan lagi.
        </Notice>

        <Card data-tour="peran">
            <CardHeader>
                <h2 id="peran" class="text-base font-medium">Peran</h2>
                <CardDescription>
                    Peran memberi sekumpulan izin sekaligus. Satu orang boleh memegang beberapa peran.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <div
                    role="group"
                    aria-labelledby="peran"
                    :aria-describedby="form.errors.roles ? 'peran-error' : undefined"
                    class="flex flex-col gap-4"
                >
                    <!-- The whole box is the label; the name and the note are named to the checkbox apart. -->
                    <Label
                        v-for="role in available_roles"
                        :key="role"
                        :for="`peran-${role}`"
                        class="flex items-start gap-3 rounded-lg border p-3 leading-snug has-data-[state=checked]:border-primary has-data-[state=checked]:bg-muted"
                    >
                        <Checkbox
                            :id="`peran-${role}`"
                            :model-value="form.roles.includes(role)"
                            :aria-labelledby="`peran-${role}-nama`"
                            :aria-describedby="`peran-${role}-isi`"
                            @update:model-value="(checked) => setRole(role, checked)"
                        />
                        <span class="flex flex-col gap-1">
                            <span :id="`peran-${role}-nama`">{{ roleLabels[role] }}</span>
                            <span :id="`peran-${role}-isi`" class="font-normal text-muted-foreground">
                                {{ roleDescriptions[role] }}
                            </span>
                        </span>
                    </Label>
                    <p v-if="form.errors.roles" id="peran-error" class="text-sm text-destructive">
                        {{ form.errors.roles }}
                    </p>
                </div>
            </CardContent>
        </Card>

        <Card data-tour="izin">
            <CardHeader>
                <h2 id="izin-langsung" class="text-base font-medium">Izin langsung</h2>
                <CardDescription>
                    Izin tambahan di luar peran. Izin yang sudah datang dari peran tetap berlaku walaupun tidak
                    dicentang di sini.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <div
                    role="group"
                    aria-labelledby="izin-langsung"
                    :aria-describedby="form.errors.permissions ? 'izin-error' : undefined"
                    class="grid gap-4 sm:grid-cols-2"
                >
                    <Label
                        v-for="permission in available_permissions"
                        :key="permission"
                        :for="`izin-${permission}`"
                        class="flex items-start gap-3 rounded-lg border p-3 leading-snug has-data-[state=checked]:border-primary has-data-[state=checked]:bg-muted"
                    >
                        <Checkbox
                            :id="`izin-${permission}`"
                            :model-value="form.permissions.includes(permission)"
                            :disabled="locked(permission)"
                            :aria-labelledby="`izin-${permission}-nama`"
                            :aria-describedby="locked(permission) ? `izin-${permission}-kunci` : undefined"
                            @update:model-value="(checked) => setPermission(permission, checked)"
                        />
                        <span class="flex flex-col gap-1">
                            <span :id="`izin-${permission}-nama`">{{ permissionLabels[permission] }}</span>
                            <span
                                v-if="locked(permission)"
                                :id="`izin-${permission}-kunci`"
                                class="font-normal text-muted-foreground"
                            >
                                Hanya admin platform yang dapat memberi atau mencabut izin ini.
                            </span>
                        </span>
                    </Label>
                    <p v-if="form.errors.permissions" id="izin-error" class="text-sm text-destructive sm:col-span-2">
                        {{ form.errors.permissions }}
                    </p>
                </div>
            </CardContent>
        </Card>

        <div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button as-child variant="ghost">
                <Link :href="employeeRoutes.people">Batal</Link>
            </Button>
            <Button data-tour="simpan" type="submit" :disabled="form.processing" :aria-busy="form.processing">
                <Spinner v-if="form.processing" />
                {{ form.processing ? 'Menyimpan…' : 'Simpan akses' }}
            </Button>
        </div>
    </form>

    <Card v-if="branches.length" data-tour="cabang" class="mt-6 max-w-3xl">
        <CardHeader>
            <h2 id="batas-cabang" class="text-base font-medium">Batas cabang</h2>
            <CardDescription>
                Tanpa centang, orang ini tidak dibatasi. Dengan centang, ia hanya melihat karyawan cabang itu, dirinya,
                dan bawahan langsungnya. Pengaturan seluruh perusahaan, penggajian, impor, ekspor, dan izin tertutup
                baginya. Admin platform tidak pernah dibatasi.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="submitLimit">
                <div role="group" aria-labelledby="batas-cabang" class="grid gap-4 sm:grid-cols-2">
                    <Label
                        v-for="branch in branches"
                        :key="branch.id"
                        :for="`cabang-${branch.id}`"
                        class="flex items-center gap-3 rounded-lg border p-3 leading-snug has-data-[state=checked]:border-primary has-data-[state=checked]:bg-muted"
                    >
                        <Checkbox
                            :id="`cabang-${branch.id}`"
                            :model-value="limit.branch_ids.includes(branch.id)"
                            @update:model-value="(checked) => setBranch(branch.id, checked)"
                        />
                        {{ branch.name }}
                    </Label>
                </div>
                <p v-if="limit.errors.branch_ids" class="text-sm text-destructive">{{ limit.errors.branch_ids }}</p>
                <Button type="submit" variant="outline" class="self-start" :disabled="limit.processing">
                    <Spinner v-if="limit.processing" />
                    Simpan batas cabang
                </Button>
            </form>
        </CardContent>
    </Card>
</template>
