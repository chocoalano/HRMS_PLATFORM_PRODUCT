<script setup lang="ts">
import { DownloadIcon, FileTextIcon, PlusIcon, SendIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import { describeProgress } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate, formatRupiah } from '@/shared/lib/format';
import { offerRoutes } from '../api/offers';
import { useOfferActions } from '../composables/useOffers';
import { offerStatusLabels, offerStatusVariant, outcomeActions, seatsNotice } from '../schemas/offer';
import type { Offer, OfferPanel, Outcome } from '../types/offer';
import OfferDialog from './OfferDialog.vue';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    tenant: string;
    application: number;
    candidate: string;
    position: string;
    offers: Offer[];
    panel: OfferPanel;
}>();

const writing = ref(false);
const changing = ref<Offer>();
const reading = ref<number | null>(null);
const { form, asking, refusal, reasonError, ask, confirm, close } = useOfferActions(props.tenant);
const seats = computed(() => seatsNotice(props.panel.seats));
/** Why nothing can be offered now, said only while it matters. */
const blocked = computed(() =>
    props.panel.blocked && (props.offers.length === 0 || props.offers.some((one) => one.can.withdraw))
        ? props.panel.blocked
        : null,
);
const outcomes: Outcome[] = ['accepted', 'declined', 'no_response'];

function write(found?: Offer) {
    changing.value = found;
    writing.value = true;
}

const dialog = computed(() => {
    const now = asking.value;
    if (!now) return null;
    if (now.kind === 'send') {
        return {
            title: 'Kirim offer ini?',
            description: `Isi surat dibekukan. ${appName.value} tidak mengirim surel ke kandidat: unduh PDF-nya lalu teruskan sendiri.`,
            confirm: 'Kirim',
            reason: false,
            required: false,
        };
    }
    if (now.kind === 'submit') {
        return {
            title: 'Ajukan persetujuan?',
            description:
                'Gaji di atas maksimum permintaan. Penyetuju permintaan tenaga kerja memutuskannya di Kotak persetujuan.',
            confirm: 'Ajukan',
            reason: false,
            required: false,
        };
    }
    if (now.kind === 'withdraw') {
        return {
            title: 'Tarik offer ini?',
            description: 'Kandidat tidak diberi tahu otomatis. Beri tahu sendiri bila offer sudah diteruskan.',
            confirm: 'Tarik offer',
            reason: true,
            required: false,
        };
    }
    const words = outcomeActions[now.kind];

    return {
        title: words.title,
        description: words.description,
        confirm: words.label,
        reason: now.kind !== 'accepted',
        required: now.kind !== 'accepted',
    };
});
</script>

<template>
    <div>
        <Card data-tour="offer">
            <CardHeader class="flex flex-wrap items-start justify-between gap-2">
                <div class="flex min-w-0 flex-col gap-1">
                    <h2 class="text-base font-medium">Offer</h2>
                    <CardDescription>Gaji dan surat hanya terlihat oleh tim rekrutmen dan HR.</CardDescription>
                </div>
                <Button v-if="panel.can_create" size="sm" @click="write()">
                    <PlusIcon aria-hidden="true" />
                    Buat offer
                </Button>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
                <Notice v-if="blocked" tone="warning">{{ blocked }}</Notice>
                <Notice v-if="seats && offers.length" :tone="seats.tone">{{ seats.text }}</Notice>

                <Empty v-if="!offers.length" class="py-6">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><FileTextIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada offer</EmptyTitle>
                        <EmptyDescription>
                            {{
                                panel.can_create
                                    ? 'Buat offer dari templat surat setelah kandidat siap ditawari.'
                                    : 'Belum ada tawaran untuk lamaran ini.'
                            }}
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>

                <ul v-else class="divide-y">
                    <li v-for="one in offers" :key="one.id" class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
                        <div class="flex flex-wrap items-center gap-2">
                            <span class="text-sm font-medium">Versi {{ one.version }}</span>
                            <Badge :variant="offerStatusVariant(one.status)">{{ offerStatusLabels[one.status] }}</Badge>
                            <Badge v-if="one.above_budget" variant="outline">Di atas maksimum</Badge>
                        </div>
                        <p class="text-sm break-words">
                            {{ one.job_title }} · {{ formatRupiah(one.salary) }} per bulan · mulai
                            {{ formatDate(one.start_date) }} · dijawab paling lambat {{ formatDate(one.expires_on) }}
                        </p>
                        <p v-if="one.approval" class="text-sm break-words text-muted-foreground">
                            Persetujuan: {{ describeProgress(one.approval) }}
                        </p>
                        <p v-if="one.sent_at" class="text-sm text-muted-foreground">Dikirim {{ one.sent_at }}</p>
                        <p v-if="one.response_reason" class="text-sm break-words">Alasan: {{ one.response_reason }}</p>
                        <Notice v-if="one.letter_problem && one.can.withdraw" tone="warning">
                            {{ one.letter_problem }}
                        </Notice>

                        <div class="flex flex-wrap gap-2">
                            <Button v-if="one.can.send" size="sm" :disabled="form.processing" @click="ask('send', one)">
                                <SendIcon aria-hidden="true" />
                                Kirim offer
                            </Button>
                            <Button
                                v-if="one.can.submit"
                                size="sm"
                                :disabled="form.processing"
                                @click="ask('submit', one)"
                            >
                                Ajukan persetujuan
                            </Button>
                            <template v-if="one.can.respond">
                                <Button
                                    v-for="outcome in outcomes"
                                    :key="outcome"
                                    size="sm"
                                    :variant="outcome === 'accepted' ? 'default' : 'outline'"
                                    :disabled="form.processing"
                                    @click="ask(outcome, one)"
                                >
                                    {{ outcomeActions[outcome].label }}
                                </Button>
                            </template>
                            <Button v-if="one.can.download" as-child size="sm" variant="outline">
                                <a :href="offerRoutes.letter(one.id)">
                                    <DownloadIcon aria-hidden="true" />
                                    Unduh PDF
                                </a>
                            </Button>
                            <Button
                                v-if="one.letter"
                                size="sm"
                                variant="ghost"
                                :aria-expanded="reading === one.id"
                                @click="reading = reading === one.id ? null : one.id"
                            >
                                {{ reading === one.id ? 'Tutup surat' : 'Lihat surat' }}
                            </Button>
                            <Button v-if="one.can.revise" size="sm" variant="outline" @click="write(one)">Ubah</Button>
                            <Button
                                v-if="one.can.withdraw"
                                size="sm"
                                variant="ghost"
                                :disabled="form.processing"
                                @click="ask('withdraw', one)"
                            >
                                Tarik
                            </Button>
                        </div>
                        <p
                            v-if="reading === one.id"
                            class="rounded-md border p-3 text-sm break-words whitespace-pre-line"
                        >
                            {{ one.letter }}
                        </p>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <ConfirmDialog
            :open="dialog !== null"
            :title="dialog?.title ?? ''"
            :description="dialog?.description ?? ''"
            :confirm-label="dialog?.confirm ?? ''"
            :destructive="asking?.kind === 'withdraw'"
            :processing="form.processing"
            @update:open="(open) => !open && close()"
            @confirm="confirm"
        >
            <Notice v-if="seats && asking?.kind === 'send'" :tone="seats.tone">{{ seats.text }}</Notice>
            <FormField
                v-if="dialog?.reason"
                id="of-reason"
                v-slot="field"
                label="Alasan"
                :error="reasonError"
                :required="dialog.required"
            >
                <Textarea
                    id="of-reason"
                    v-model="form.reason"
                    maxlength="500"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
        </ConfirmDialog>

        <OfferDialog
            v-model:open="writing"
            :tenant="tenant"
            :application="application"
            :candidate="candidate"
            :position="position"
            :panel="panel"
            :offer="changing"
        />
    </div>
</template>
