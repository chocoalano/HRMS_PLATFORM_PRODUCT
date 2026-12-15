<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { DownloadIcon, PenLineIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import SignatureBadge from '../../components/SignatureBadge.vue';
import { useOwnSignature } from '../../composables/useOwnSignature';
import type { SignatureRequest } from '../../types';

const props = defineProps<{
    tenant: string;
    request: SignatureRequest;
}>();

const { signature, sign, refusing, refusal, refuse } = useOwnSignature(props.tenant, () => props.request.id);

const waiting = computed(() => props.request.state === 'sent' || props.request.state === 'viewed');
const page = usePage();
const refused = computed(() => page.props.errors.state);

const guide = computed(() => ({
    id: 'tanda-tangan',
    tour: [
        { target: 'isi', title: 'Isi dokumen', text: 'Baca seluruhnya sebelum menanggapi.' },
        { target: 'tanggapan', title: 'Tanggapan Anda', text: 'Setujui lalu tanda tangani, atau tolak dengan alasan.' },
    ],
    steps: waiting.value
        ? [
              'Baca seluruh isi dokumen.',
              'Bila setuju, centang pernyataan persetujuan lalu tekan Tanda tangani.',
              'Bila ada yang tidak sesuai, tekan Tolak dan tulis alasannya agar HR bisa memperbaikinya.',
          ]
        : ['Dokumen ini sudah selesai diproses. Salinan yang ditandatangani bisa diunduh di bawah isinya.'],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="request.title"
        description="Dokumen dari perusahaan untuk Anda tanda tangani."
        :back="{ href: employeeRoutes.profile, label: 'Profil saya' }"
    />

    <div class="flex max-w-3xl flex-col gap-6">
        <Notice tone="warning">
            Simulasi: tanda tangan di sini belum tersertifikasi, jadi belum setara tanda tangan elektronik resmi.
        </Notice>
        <Notice v-if="refused" tone="danger">{{ refused }}</Notice>

        <Card data-tour="isi">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Isi dokumen</h2>
                <SignatureBadge :state="request.state" />
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <p class="max-w-prose text-sm leading-relaxed break-words whitespace-pre-line">{{ request.letter }}</p>
                <dl class="grid gap-3 border-t pt-4 text-sm sm:grid-cols-2">
                    <div v-if="request.hr_signed_at">
                        <dt class="text-muted-foreground">Ditandatangani perusahaan</dt>
                        <dd>{{ request.hr_name }}, {{ formatDateTime(request.hr_signed_at) }}</dd>
                    </div>
                    <div v-if="request.signed_at">
                        <dt class="text-muted-foreground">Ditandatangani karyawan</dt>
                        <dd>{{ request.signer_name }}, {{ formatDateTime(request.signed_at) }}</dd>
                    </div>
                    <div v-if="request.declined_at">
                        <dt class="text-muted-foreground">Ditolak pada {{ formatDateTime(request.declined_at) }}</dt>
                        <dd class="break-words">{{ request.decline_reason }}</dd>
                    </div>
                </dl>
                <!-- A plain link: the answer is a file, not a page. -->
                <Button v-if="request.document_id" as-child variant="outline" class="w-fit">
                    <a :href="employeeRoutes.ownDocument(request.document_id)">
                        <DownloadIcon aria-hidden="true" />
                        Unduh salinan bertanda tangan
                    </a>
                </Button>
            </CardContent>
        </Card>

        <Card data-tour="tanggapan" v-if="waiting">
            <CardHeader>
                <h2 class="text-base font-medium">Tanggapan Anda</h2>
            </CardHeader>
            <CardContent class="flex flex-col gap-5">
                <form novalidate class="flex flex-col gap-3" @submit.prevent="sign">
                    <div class="flex items-start gap-3">
                        <Checkbox
                            id="agreed"
                            v-model="signature.agreed"
                            class="mt-0.5"
                            :aria-invalid="signature.errors.agreed ? true : undefined"
                        />
                        <Label for="agreed" class="leading-snug">
                            Saya sudah membaca dokumen ini dan menyetujui isinya.
                        </Label>
                    </div>
                    <p v-if="signature.errors.agreed" class="text-sm text-destructive">
                        {{ signature.errors.agreed }}
                    </p>
                    <Button type="submit" class="w-fit" :disabled="signature.processing">
                        <PenLineIcon aria-hidden="true" />
                        {{ signature.processing ? 'Menandatangani…' : 'Tanda tangani' }}
                    </Button>
                </form>

                <form v-if="refusing" novalidate class="flex flex-col gap-3 border-t pt-4" @submit.prevent="refuse">
                    <FormField
                        id="reason"
                        v-slot="field"
                        label="Alasan menolak"
                        :error="refusal.errors.reason"
                        required
                    >
                        <Textarea
                            id="reason"
                            v-model="refusal.reason"
                            rows="3"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" variant="destructive" :disabled="refusal.processing">
                            Kirim penolakan
                        </Button>
                        <Button type="button" variant="outline" @click="refusing = false">Tidak jadi</Button>
                    </div>
                </form>
                <Button v-else variant="ghost" class="w-fit" @click="refusing = true">Tolak dokumen ini</Button>
            </CardContent>
        </Card>
    </div>
</template>
