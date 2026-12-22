<script setup lang="ts">
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { useCourseForm } from '../composables/useCourseForm';

const props = defineProps<{ editor: ReturnType<typeof useCourseForm> }>();
const { form, editing, problem, save } = props.editor;
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Kursus baru</DialogTitle>
                <DialogDescription>Disimpan sebagai draf. Bab dan materinya ditambahkan sesudah ini.</DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField
                    id="course-title"
                    v-slot="field"
                    label="Judul"
                    required
                    :error="problem || form.errors.title"
                >
                    <Input
                        id="course-title"
                        v-model="form.title"
                        maxlength="150"
                        placeholder="Mis. Keselamatan kerja dasar"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="course-about" v-slot="field" label="Deskripsi" :error="form.errors.description">
                    <Textarea
                        id="course-about"
                        v-model="form.description"
                        maxlength="2000"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex items-center gap-3">
                    <Checkbox
                        id="course-mandatory"
                        :model-value="form.mandatory"
                        @update:model-value="(on) => (form.mandatory = on === true)"
                    />
                    <Label for="course-mandatory" class="font-normal">Kursus wajib</Label>
                </div>
                <FormField
                    id="course-days"
                    v-slot="field"
                    label="Tenggat (hari sejak ditugaskan)"
                    :hint="form.mandatory ? 'Wajib diisi untuk kursus wajib.' : 'Boleh dikosongkan.'"
                    :required="form.mandatory"
                    :error="form.errors.due_days"
                >
                    <Input
                        id="course-days"
                        v-model="form.due_days"
                        inputmode="numeric"
                        maxlength="3"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Buat draf
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
