<script setup lang="ts">
import FormField from '@/shared/components/layout/FormField.vue';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Textarea } from '@/shared/components/ui/textarea';

// What a machine that sends on its own is recognised by. Used when adding one and when changing it.
defineProps<{ id: string; errors: Partial<Record<string, string>> }>();

const serial = defineModel<string>('serial', { required: true });
const networks = defineModel<string>('networks', { required: true });
const readsStatus = defineModel<boolean>('readsStatus', { required: true });
</script>

<template>
    <div class="flex flex-col gap-4">
        <FormField
            :id="`${id}-serial`"
            v-slot="field"
            label="Nomor seri (SN)"
            hint="Isi bila mesin mengirim sendiri (ADMS). Kosongkan bila memakai program penghubung."
            :error="errors.serial_number"
        >
            <Input
                :id="`${id}-serial`"
                v-model="serial"
                autocomplete="off"
                maxlength="40"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <template v-if="serial.trim()">
            <FormField
                :id="`${id}-networks`"
                v-slot="field"
                label="Jaringan yang diizinkan"
                hint="Alamat IP publik kantor atau rentang CIDR, dipisah koma. Kosong berarti dari mana saja."
                :error="errors.allowed_networks"
            >
                <Textarea
                    :id="`${id}-networks`"
                    v-model="networks"
                    rows="2"
                    placeholder="203.0.113.7, 198.51.100.0/24"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <div class="flex items-start gap-2">
                <Checkbox
                    :id="`${id}-status`"
                    :model-value="readsStatus"
                    @update:model-value="readsStatus = $event === true"
                />
                <Label :for="`${id}-status`" class="flex flex-col items-start gap-1 font-normal">
                    Karyawan menekan tombol masuk/pulang di mesin
                    <span class="text-muted-foreground">
                        Bila tidak dicentang, masuk dan pulang dibaca dari waktunya.
                    </span>
                </Label>
            </div>
        </template>
    </div>
</template>
