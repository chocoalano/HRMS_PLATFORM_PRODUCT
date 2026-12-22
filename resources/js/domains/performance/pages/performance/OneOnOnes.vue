<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { MessagesSquareIcon, PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import { useScheduler } from '../../composables/useMeetings';
import { meetingDay, meetingStatusLabels } from '../../schemas/performance';
import type { ActionItem, Counterpart, MeetingRow } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    today: string;
    meetings: MeetingRow[];
    actions: ActionItem[];
    counterparts: Counterpart[];
}>();

const { form, open, errorOf, ask, save } = useScheduler(props.tenant);

const choices = computed(() =>
    props.counterparts.map((one) => ({
        value: String(one.id),
        label: `${one.name} (${one.side === 'manager' ? 'bawahan' : 'atasan'})`,
    })),
);
/** Those still to come, the nearest first; then the rest, the newest first. */
const coming = computed(() => props.meetings.filter((one) => one.status === 'planned').toReversed());
const past = computed(() => props.meetings.filter((one) => one.status !== 'planned'));
const groups = computed(() =>
    [
        { title: 'Terjadwal', meetings: coming.value },
        { title: 'Riwayat', meetings: past.value },
    ].filter((group) => group.meetings.length),
);

const guide = {
    id: 'performance-one-on-ones',
    tour: [
        { target: 'jadwalkan', title: 'Jadwalkan', text: 'Buat pertemuan dengan atasan atau bawahan langsung.' },
        { target: 'tugas', title: 'Action item saya', text: 'Yang Anda sanggupi dan belum selesai.' },
        { target: 'daftar', title: 'Pertemuan', text: 'Buka pertemuan untuk agenda, catatan, dan action item.' },
    ],
    steps: [
        'Jadwalkan pertemuan lalu tulis agendanya bersama.',
        'Catatan dan action item hanya dilihat kalian berdua.',
        'Catatan pribadi atasan hanya dibaca penulisnya.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="1-on-1" description="Pertemuan atasan dan bawahan beserta tindak lanjutnya.">
        <template #actions>
            <Button v-if="counterparts.length" data-tour="jadwalkan" @click="ask()">
                <PlusIcon aria-hidden="true" />
                Jadwalkan 1-on-1
            </Button>
        </template>
    </PageHeader>

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!has_record" tone="warning"> Akun Anda belum terhubung ke data karyawan. Hubungi HR. </Notice>
        <Notice v-else-if="!counterparts.length">
            Belum ada atasan atau bawahan langsung yang bisa Anda ajak bertemu.
        </Notice>

        <Card v-if="actions.length" data-tour="tugas">
            <CardHeader><h2 class="text-base font-medium">Action item saya</h2></CardHeader>
            <CardContent>
                <ul class="divide-y">
                    <li
                        v-for="one in actions"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-2"
                    >
                        <Link
                            :href="performanceRoutes.meeting(one.meeting_id)"
                            class="min-w-0 break-words underline-offset-4 hover:underline"
                        >
                            {{ one.title }}
                        </Link>
                        <Badge :variant="one.overdue ? 'destructive' : 'secondary'">
                            {{ one.overdue ? 'Lewat tenggat' : 'Tenggat' }} {{ formatDate(one.due_on) }}
                        </Badge>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Empty v-if="!meetings.length" data-tour="daftar">
            <EmptyHeader>
                <EmptyMedia variant="icon"><MessagesSquareIcon /></EmptyMedia>
                <EmptyTitle>Belum ada pertemuan</EmptyTitle>
                <EmptyDescription>Pertemuan yang Anda buat atau dibuat untuk Anda tampil di sini.</EmptyDescription>
            </EmptyHeader>
        </Empty>

        <div v-else data-tour="daftar" class="flex min-w-0 flex-col gap-6">
            <section v-for="group in groups" :key="group.title" class="flex min-w-0 flex-col gap-3">
                <h2 class="text-base font-medium">{{ group.title }}</h2>
                <Card>
                    <CardContent>
                        <ul class="divide-y">
                            <li
                                v-for="one in group.meetings"
                                :key="one.id"
                                class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0 last:pb-0"
                            >
                                <span class="min-w-0 break-words">
                                    <span class="font-medium">{{ one.with }}</span>
                                    <span class="block text-sm text-muted-foreground">
                                        {{ meetingDay(one.scheduled_on, one.scheduled_time) }} -
                                        {{ one.side === 'manager' ? 'bawahan Anda' : 'atasan Anda' }}
                                    </span>
                                </span>
                                <span class="flex flex-wrap items-center gap-2">
                                    <Badge v-if="one.open_actions" variant="outline">
                                        {{ one.open_actions }} action item
                                    </Badge>
                                    <Badge :variant="one.status === 'held' ? 'default' : 'secondary'">
                                        {{ meetingStatusLabels[one.status] }}
                                    </Badge>
                                    <Button as-child variant="outline" size="sm">
                                        <Link
                                            :href="performanceRoutes.meeting(one.id)"
                                            :aria-label="`Buka pertemuan dengan ${one.with}`"
                                        >
                                            Buka
                                        </Link>
                                    </Button>
                                </span>
                            </li>
                        </ul>
                    </CardContent>
                </Card>
            </section>
        </div>
    </div>

    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Jadwalkan 1-on-1</DialogTitle>
                <DialogDescription>Hanya Anda dan orang yang dipilih yang bisa melihatnya.</DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField
                    id="meeting-with"
                    v-slot="field"
                    label="Dengan"
                    required
                    :error="errorOf('with_employee_id')"
                >
                    <OptionSelect
                        id="meeting-with"
                        v-model="form.with_employee_id"
                        class="w-full"
                        :options="choices"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <FormField
                        id="meeting-day"
                        v-slot="field"
                        label="Tanggal"
                        required
                        :error="errorOf('scheduled_on')"
                    >
                        <DatePicker
                            id="meeting-day"
                            v-model="form.scheduled_on"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="meeting-time" v-slot="field" label="Jam" :error="errorOf('scheduled_time')">
                        <Input
                            id="meeting-time"
                            v-model="form.scheduled_time"
                            maxlength="5"
                            placeholder="mis. 09:30"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="meeting-agenda" v-slot="field" label="Agenda" :error="errorOf('agenda')">
                    <Textarea
                        id="meeting-agenda"
                        v-model="form.agenda"
                        rows="4"
                        maxlength="2000"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
