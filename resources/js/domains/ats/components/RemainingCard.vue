<script setup lang="ts">
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { useChannelPosts } from '../composables/useReports';

const props = defineProps<{ tenant: string; today: string; requisition: number; remaining: number }>();

const { closure, ending, refusal, endRemaining } = useChannelPosts(props.tenant, props.today, () => props.requisition);
</script>

<template>
    <Card data-tour="sisa-lamaran">
        <CardHeader>
            <h2 class="text-base font-medium">Lamaran yang masih berjalan</h2>
            <CardDescription>
                {{ remaining }} lamaran belum selesai. Selama berjalan, masa simpan datanya belum dihitung.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <Button variant="outline" class="w-fit" @click="ending = true">Akhiri semuanya</Button>
        </CardContent>
    </Card>

    <ConfirmDialog
        v-model:open="ending"
        title="Akhiri lamaran yang masih berjalan?"
        description="Lamarannya ditolak dengan alasan permintaan ditutup, offer yang masih hidup ditarik, dan wawancara yang akan datang dibatalkan. Kandidat di tahap Hired dan yang sudah menerima offer tidak diubah. Kandidat tidak dikirimi apa pun."
        confirm-label="Akhiri semuanya"
        destructive
        :processing="closure.processing"
        @confirm="endRemaining"
    />
</template>
