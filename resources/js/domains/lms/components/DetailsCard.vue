<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { watch } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { lmsRoutes } from '../api/lms';
import type { Course } from '../types/lms';

/** What the draft is called, and the course's own settings, which hold for every version. */
const props = defineProps<{ tenant: string; course: Course }>();

const words = useForm({
    tenant: props.tenant,
    title: props.course.draft?.title ?? '',
    description: props.course.draft?.description ?? '',
});
const settings = useForm({
    tenant: props.tenant,
    mandatory: props.course.mandatory,
    due_days: props.course.due_days === null ? '' : String(props.course.due_days),
    certificate: props.course.certificate,
    validity_months: props.course.validity_months === null ? '' : String(props.course.validity_months),
    renew_days: String(props.course.renew_days),
});

// A draft made or thrown away on this page brings other words with it.
watch(
    () => props.course.draft?.number,
    () => {
        words.title = props.course.draft?.title ?? '';
        words.description = props.course.draft?.description ?? '';
        words.clearErrors();
    },
);

const saveWords = () => words.put(lmsRoutes.course(props.course.id), { preserveScroll: true });
const saveSettings = () =>
    settings
        .transform((data) => ({
            ...data,
            due_days: data.due_days === '' ? null : data.due_days,
            validity_months: data.validity_months === '' ? null : data.validity_months,
            renew_days: data.renew_days === '' ? null : data.renew_days,
        }))
        .put(lmsRoutes.settings(props.course.id), { preserveScroll: true });
</script>

<template>
    <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card v-if="course.draft">
            <CardHeader>
                <CardTitle>Judul dan deskripsi</CardTitle>
                <CardDescription>Ikut versi: yang sudah terbit tidak berubah.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="saveWords">
                    <FormField id="draft-title" v-slot="field" label="Judul" required :error="words.errors.title">
                        <Input
                            id="draft-title"
                            v-model="words.title"
                            maxlength="150"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="draft-about" v-slot="field" label="Deskripsi" :error="words.errors.description">
                        <Textarea
                            id="draft-about"
                            v-model="words.description"
                            maxlength="2000"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" variant="outline" class="self-start" :disabled="words.processing">
                        <Spinner v-if="words.processing" />
                        Simpan judul
                    </Button>
                </form>
            </CardContent>
        </Card>
        <Card>
            <CardHeader>
                <CardTitle>Pengaturan</CardTitle>
                <CardDescription>
                    Tenggat berlaku untuk penugasan sesudah disimpan, sertifikat untuk penyelesaian sesudahnya.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="saveSettings">
                    <div class="flex items-center gap-3">
                        <Checkbox
                            id="settings-mandatory"
                            :model-value="settings.mandatory"
                            @update:model-value="(on) => (settings.mandatory = on === true)"
                        />
                        <Label for="settings-mandatory" class="font-normal">Kursus wajib</Label>
                    </div>
                    <FormField
                        id="settings-days"
                        v-slot="field"
                        label="Tenggat (hari sejak ditugaskan)"
                        :required="settings.mandatory"
                        :error="settings.errors.due_days"
                    >
                        <Input
                            id="settings-days"
                            v-model="settings.due_days"
                            inputmode="numeric"
                            maxlength="3"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex items-center gap-3">
                        <Checkbox
                            id="settings-certificate"
                            :model-value="settings.certificate"
                            @update:model-value="(on) => (settings.certificate = on === true)"
                        />
                        <Label for="settings-certificate" class="font-normal">Terbitkan sertifikat saat selesai</Label>
                    </div>
                    <template v-if="settings.certificate">
                        <FormField
                            id="settings-validity"
                            v-slot="field"
                            label="Masa berlaku sertifikat (bulan)"
                            hint="Kosongkan bila berlaku tanpa batas."
                            :error="settings.errors.validity_months"
                        >
                            <Input
                                id="settings-validity"
                                v-model="settings.validity_months"
                                inputmode="numeric"
                                maxlength="3"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            v-if="settings.validity_months !== ''"
                            id="settings-renew"
                            v-slot="field"
                            label="Tugaskan ulang sebelum berakhir (hari)"
                            hint="Kursus ditugaskan lagi sekali, sekian hari sebelum sertifikat habis. Paling banyak setengah masa berlaku (15 hari untuk tiap bulan), dan tidak lebih dari 180 hari."
                            :error="settings.errors.renew_days"
                        >
                            <Input
                                id="settings-renew"
                                v-model="settings.renew_days"
                                inputmode="numeric"
                                maxlength="3"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </template>
                    <Button type="submit" variant="outline" class="self-start" :disabled="settings.processing">
                        <Spinner v-if="settings.processing" />
                        Simpan pengaturan
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>
</template>
