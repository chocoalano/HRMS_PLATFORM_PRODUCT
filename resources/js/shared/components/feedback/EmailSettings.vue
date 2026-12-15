<script setup lang="ts">
import { router, useForm } from '@inertiajs/vue3';
import { RotateCcwIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import NotificationTemplateForm, { type Template } from '@/shared/components/feedback/NotificationTemplateForm.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';

export type CompanyEmail = {
    kinds: string[];
    closing: string | null;
    templates: Template[];
    failed: { id: number; name: string; title: string; error: string | null; attempts: number }[];
    /** The last 90 days. */
    stats: { notices: number; read: number; queued: number; sent: number; failed: number; suppressed: number };
};

const props = defineProps<{
    tenant: string;
    /** Whether this person is emailed. */
    email: boolean;
    /** Only for whoever keeps the company's settings. */
    company: CompanyEmail | null;
}>();

const kinds = [
    { value: 'approvals', label: 'Persetujuan yang menunggu' },
    { value: 'decisions', label: 'Jawaban atas pengajuan' },
    { value: 'announcements', label: 'Pengumuman' },
    { value: 'attendance', label: 'Absensi, koreksi, dan tukar shift' },
    { value: 'other', label: 'Pengingat lain' },
];

const wording = ref('approvals');
const worded = computed(() => props.company?.templates.find((one) => one.kind === wording.value));

const readShare = computed(() => {
    const stats = props.company?.stats;

    return stats?.notices ? Math.round((stats.read / stats.notices) * 100) : 0;
});

const mine = ref(props.email);
function choose(email: boolean) {
    mine.value = email;
    router.put(
        '/notification-preferences',
        { tenant: props.tenant, email },
        { preserveScroll: true, onError: () => (mine.value = props.email) },
    );
}

const form = useForm({
    tenant: props.tenant,
    kinds: [...(props.company?.kinds ?? [])],
    closing: props.company?.closing ?? '',
});
function toggle(kind: string, on: boolean) {
    form.kinds = on ? [...form.kinds, kind] : form.kinds.filter((one) => one !== kind);
}
const save = () => form.put('/notification-settings', { preserveScroll: true });

const retry = (id: number) =>
    router.post(`/notification-deliveries/${id}/retry`, { tenant: props.tenant }, { preserveScroll: true });
const retryAll = () => router.put('/notification-deliveries/retry', { tenant: props.tenant }, { preserveScroll: true });
</script>

<template>
    <Card data-tour="email" class="mt-6">
        <CardHeader>
            <h2 class="text-base font-medium">Email</h2>
            <CardDescription>Pemberitahuan di aplikasi tetap muncul walau email dimatikan.</CardDescription>
        </CardHeader>
        <CardContent>
            <div class="flex items-center gap-2">
                <Checkbox id="email-saya" :model-value="mine" @update:model-value="choose($event === true)" />
                <Label for="email-saya" class="font-normal">Kirim juga ke email saya</Label>
            </div>
        </CardContent>
    </Card>

    <Card v-if="company" data-tour="email-perusahaan" class="mt-6">
        <CardHeader>
            <h2 class="text-base font-medium">Email perusahaan</h2>
            <CardDescription
                >Berlaku untuk semua orang. Yang sudah dibaca di aplikasi tidak diemailkan.</CardDescription
            >
        </CardHeader>
        <CardContent class="flex flex-col gap-6">
            <dl class="grid gap-3 text-sm sm:grid-cols-2">
                <div class="rounded-lg border p-3">
                    <dt class="text-muted-foreground">Pemberitahuan 90 hari terakhir</dt>
                    <dd class="font-medium">
                        {{ `${company.stats.notices} pemberitahuan, ${readShare}% sudah dibaca` }}
                    </dd>
                </div>
                <div class="rounded-lg border p-3">
                    <dt class="text-muted-foreground">Email 90 hari terakhir</dt>
                    <dd class="font-medium">
                        {{
                            `${company.stats.sent} terkirim, ${company.stats.failed} gagal, ${company.stats.suppressed} ditahan, ${company.stats.queued} antre`
                        }}
                    </dd>
                </div>
            </dl>

            <form class="flex flex-col gap-4" @submit.prevent="save">
                <div class="flex flex-col gap-3" role="group" aria-label="Jenis yang diemailkan">
                    <p class="text-sm font-medium">Jenis yang diemailkan</p>
                    <div v-for="kind in kinds" :key="kind.value" class="flex items-center gap-2">
                        <Checkbox
                            :id="`jenis-${kind.value}`"
                            :model-value="form.kinds.includes(kind.value)"
                            @update:model-value="toggle(kind.value, $event === true)"
                        />
                        <Label :for="`jenis-${kind.value}`" class="font-normal">{{ kind.label }}</Label>
                    </div>
                    <p v-if="form.errors.kinds" class="text-sm text-destructive">{{ form.errors.kinds }}</p>
                </div>
                <FormField
                    id="salam"
                    v-slot="{ describedby, invalid }"
                    label="Salam penutup"
                    hint="Opsional. Ditulis di akhir setiap email."
                    :error="form.errors.closing"
                >
                    <Textarea
                        id="salam"
                        v-model="form.closing"
                        maxlength="500"
                        :aria-describedby="describedby"
                        :aria-invalid="invalid"
                    />
                </FormField>
                <Button type="submit" class="self-start" :disabled="form.processing">
                    {{ form.processing ? 'Menyimpan…' : 'Simpan pengaturan' }}
                </Button>
            </form>

            <div data-tour="templat" class="flex flex-col gap-4 rounded-lg border p-3">
                <div>
                    <h3 class="text-sm font-medium">Prioritas dan templat</h3>
                    <p class="text-sm text-muted-foreground">
                        Per jenis. Judul dan pembuka boleh memakai {judul}, {nama}, dan {perusahaan}.
                    </p>
                </div>
                <FormField id="templat-jenis" label="Jenis pemberitahuan">
                    <OptionSelect id="templat-jenis" v-model="wording" class="w-full" :options="kinds" />
                </FormField>
                <NotificationTemplateForm v-if="worded" :key="worded.kind" :tenant="tenant" :template="worded" />
            </div>

            <div class="flex flex-col gap-3">
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <h3 class="text-sm font-medium">Email yang gagal</h3>
                    <Button v-if="company.failed.length" size="sm" variant="outline" @click="retryAll">
                        <RotateCcwIcon aria-hidden="true" />
                        Kirim ulang semua
                    </Button>
                </div>
                <p v-if="!company.failed.length" class="text-sm text-muted-foreground">Tidak ada email yang gagal.</p>
                <ul v-else class="divide-y">
                    <li
                        v-for="one in company.failed"
                        :key="one.id"
                        class="flex flex-col gap-2 py-3 sm:flex-row sm:items-center sm:justify-between"
                    >
                        <div class="min-w-0 text-sm">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="break-words">{{ one.title }}</p>
                            <p class="text-muted-foreground">
                                {{ `${one.attempts} kali dicoba. ${one.error ?? ''}` }}
                            </p>
                        </div>
                        <Button
                            size="sm"
                            variant="ghost"
                            :aria-label="`Kirim ulang ke ${one.name}: ${one.title}`"
                            @click="retry(one.id)"
                        >
                            Kirim ulang
                        </Button>
                    </li>
                </ul>
            </div>
        </CardContent>
    </Card>
</template>
