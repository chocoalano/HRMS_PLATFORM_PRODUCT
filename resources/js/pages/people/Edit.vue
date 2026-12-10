<script setup lang="ts">
import { Link, useForm, usePage } from '@inertiajs/vue3';
import { CircleAlertIcon } from '@lucide/vue';

import PageHeader from '@/components/PageHeader.vue';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Label } from '@/components/ui/label';
import { permissionLabels, roleDescriptions, roleLabels } from '@/lib/labels';
import type { Permission, Role } from '@/types';

const props = defineProps<{
    tenant: string;
    person: { id: number; name: string; email: string };
    /** The roles the person holds now. */
    roles: Role[];
    /** The permissions given to the person directly, besides their roles. */
    permissions: Permission[];
    available_roles: Role[];
    available_permissions: Permission[];
}>();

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

function submit() {
    form.put(`/people/${props.person.id}`, { preserveScroll: 'errors' });
}
</script>

<template>
    <PageHeader
        :title="person.name"
        :head-title="`Akses ${person.name}`"
        :description="person.email"
        :back="{ href: '/people', label: 'Izin' }"
    />

    <form novalidate class="flex max-w-3xl flex-col gap-6" @submit.prevent="submit">
        <Alert v-if="form.hasErrors" variant="destructive">
            <CircleAlertIcon aria-hidden="true" />
            <AlertTitle>Akses belum disimpan</AlertTitle>
            <AlertDescription>Perbaiki pilihan yang ditandai di bawah, lalu simpan lagi.</AlertDescription>
        </Alert>

        <Card>
            <CardHeader>
                <h2 id="peran" class="text-base font-medium">Peran</h2>
                <CardDescription>
                    Peran memberi sekumpulan izin sekaligus. Satu orang boleh memegang beberapa peran.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <fieldset
                    aria-labelledby="peran"
                    :aria-describedby="form.errors.roles ? 'peran-error' : undefined"
                    class="flex flex-col gap-4"
                >
                    <div v-for="role in available_roles" :key="role" class="flex items-start gap-3">
                        <Checkbox
                            :id="`peran-${role}`"
                            class="mt-0.5"
                            :model-value="form.roles.includes(role)"
                            :aria-describedby="`peran-${role}-isi`"
                            @update:model-value="(checked) => setRole(role, checked)"
                        />
                        <div class="flex flex-col gap-1">
                            <Label :for="`peran-${role}`">{{ roleLabels[role] }}</Label>
                            <p :id="`peran-${role}-isi`" class="text-sm text-muted-foreground">
                                {{ roleDescriptions[role] }}
                            </p>
                        </div>
                    </div>
                    <p v-if="form.errors.roles" id="peran-error" class="text-sm text-destructive">
                        {{ form.errors.roles }}
                    </p>
                </fieldset>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 id="izin-langsung" class="text-base font-medium">Izin langsung</h2>
                <CardDescription>
                    Izin tambahan di luar peran. Izin yang sudah datang dari peran tetap berlaku walaupun tidak
                    dicentang di sini.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <fieldset
                    aria-labelledby="izin-langsung"
                    :aria-describedby="form.errors.permissions ? 'izin-error' : undefined"
                    class="grid gap-4 sm:grid-cols-2"
                >
                    <div v-for="permission in available_permissions" :key="permission" class="flex items-start gap-3">
                        <Checkbox
                            :id="`izin-${permission}`"
                            class="mt-0.5"
                            :model-value="form.permissions.includes(permission)"
                            :disabled="locked(permission)"
                            :aria-describedby="locked(permission) ? `izin-${permission}-kunci` : undefined"
                            @update:model-value="(checked) => setPermission(permission, checked)"
                        />
                        <div class="flex flex-col gap-1">
                            <Label :for="`izin-${permission}`">{{ permissionLabels[permission] }}</Label>
                            <p
                                v-if="locked(permission)"
                                :id="`izin-${permission}-kunci`"
                                class="text-sm text-muted-foreground"
                            >
                                Hanya admin platform yang dapat memberi atau mencabut izin ini.
                            </p>
                        </div>
                    </div>
                    <p v-if="form.errors.permissions" id="izin-error" class="text-sm text-destructive sm:col-span-2">
                        {{ form.errors.permissions }}
                    </p>
                </fieldset>
            </CardContent>
        </Card>

        <div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button as-child variant="ghost">
                <Link href="/people">Batal</Link>
            </Button>
            <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                {{ form.processing ? 'Menyimpan…' : 'Simpan akses' }}
            </Button>
        </div>
    </form>
</template>
