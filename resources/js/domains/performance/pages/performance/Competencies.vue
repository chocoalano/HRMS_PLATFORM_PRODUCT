<script setup lang="ts">
import { ArchiveIcon, AwardIcon, PencilIcon, PlusIcon } from '@lucide/vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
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
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useCompetencies } from '../../composables/useCompetencies';
import type { Competency } from '../../types/performance';

const props = defineProps<{ tenant: string; competencies: Competency[] }>();

const library = useCompetencies(props.tenant);
const { form, editing, current, archiving, asking, errorOf } = library;

const guide = {
    id: 'performance-competencies',
    tour: [
        { target: 'baru', title: 'Kompetensi baru', text: 'Tulis nama dan arti setiap tingkat dari 1 sampai 5.' },
        { target: 'daftar', title: 'Pustaka', text: 'Kompetensi di sini bisa dipilih pada setiap siklus.' },
    ],
    steps: [
        'Tulis kompetensi beserta penjelasan lima tingkatnya, agar penilai memakai ukuran yang sama.',
        'Pilih kompetensi yang dinilai dari halaman sebuah siklus.',
        'Mengubah atau mengarsipkan tidak mengubah siklus yang sudah mengambilnya.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Kompetensi" description="Perilaku dan keahlian yang dinilai, beserta rubriknya.">
        <template #actions>
            <Button data-tour="baru" @click="library.open()">
                <PlusIcon aria-hidden="true" />
                Kompetensi baru
            </Button>
        </template>
    </PageHeader>

    <div data-tour="daftar" class="flex flex-col gap-4">
        <Empty v-if="!competencies.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><AwardIcon /></EmptyMedia>
                <EmptyTitle>Pustaka masih kosong</EmptyTitle>
                <EmptyDescription>Tambahkan kompetensi pertama.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <Card v-for="one in competencies" :key="one.id">
            <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
                <span class="flex min-w-0 flex-wrap items-center gap-2">
                    <h2 class="text-base font-medium break-words">{{ one.name }}</h2>
                    <Badge v-if="one.archived" variant="secondary">Diarsipkan</Badge>
                </span>
                <span v-if="!one.archived" class="flex items-center gap-2">
                    <Button variant="outline" size="sm" :aria-label="`Ubah ${one.name}`" @click="library.open(one)">
                        <PencilIcon aria-hidden="true" />
                        Ubah
                    </Button>
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="`Arsipkan ${one.name}`"
                        @click="archiving = one"
                    >
                        <ArchiveIcon aria-hidden="true" />
                    </Button>
                </span>
            </CardHeader>
            <CardContent class="flex flex-col gap-2 text-sm">
                <p v-if="one.description" class="break-words whitespace-pre-line text-muted-foreground">
                    {{ one.description }}
                </p>
                <ol class="list-decimal pl-5">
                    <li v-for="(level, at) in one.levels" :key="at" class="break-words">{{ level }}</li>
                </ol>
            </CardContent>
        </Card>
    </div>

    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader>
                <DialogTitle>{{ current === null ? 'Kompetensi baru' : 'Ubah kompetensi' }}</DialogTitle>
                <DialogDescription>Jelaskan apa yang terlihat pada setiap tingkat.</DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="library.save">
                <FormField id="co-name" v-slot="field" label="Nama" required :error="errorOf('name')">
                    <Input
                        id="co-name"
                        v-model="form.name"
                        maxlength="120"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="co-description" v-slot="field" label="Deskripsi" :error="errorOf('description')">
                    <Textarea
                        id="co-description"
                        v-model="form.description"
                        maxlength="1000"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div role="group" aria-labelledby="co-levels" class="flex flex-col gap-2">
                    <p id="co-levels" class="text-sm font-medium">Arti setiap tingkat</p>
                    <div v-for="(_, at) in form.levels" :key="at" class="flex items-start gap-2">
                        <span class="w-4 shrink-0 pt-2 text-sm text-muted-foreground">{{ at + 1 }}</span>
                        <Textarea v-model="form.levels[at]" maxlength="500" :aria-label="`Tingkat ${at + 1}`" />
                    </div>
                    <p v-if="errorOf('levels')" class="text-sm text-destructive">{{ errorOf('levels') }}</p>
                </div>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <ConfirmDialog
        v-model:open="asking"
        title="Arsipkan kompetensi?"
        :description="`${archiving?.name} tidak bisa dipilih lagi. Siklus yang sudah memakainya tetap memilikinya.`"
        confirm-label="Arsipkan"
        destructive
        @confirm="library.archive"
    />
</template>
