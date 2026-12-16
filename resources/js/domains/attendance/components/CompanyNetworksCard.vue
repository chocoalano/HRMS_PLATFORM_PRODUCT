<script setup lang="ts">
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Textarea } from '@/shared/components/ui/textarea';
import { useNetworks } from '../composables/useNetworks';

const props = defineProps<{ tenant: string; saved: string; yourIp: string }>();

const { form, save } = useNetworks(props.tenant, props.saved);
</script>

<template>
    <Card class="max-w-2xl" data-tour="jaringan">
        <CardHeader>
            <h2 class="text-base font-medium">Jaringan seluruh perusahaan</h2>
            <CardDescription>
                Alamat IP publik yang diterima di semua lokasi, di samping daftar tiap lokasi. Kosong berarti tidak ada
                daftar bersama. Aturan dan Wi-Fi diisi di masing-masing lokasi. Penugasan fleksibel tidak diperiksa.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
                <FormField
                    id="company-networks"
                    v-slot="field"
                    label="Alamat IP publik"
                    :hint="`Alamat atau blok CIDR, dipisah koma atau baris. Alamat Anda sekarang: ${yourIp}.`"
                    :error="form.errors.allowed_networks"
                >
                    <Textarea
                        id="company-networks"
                        v-model="form.allowed_networks"
                        rows="3"
                        placeholder="203.0.113.7, 198.51.100.0/24"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <Button type="submit" class="self-start" :disabled="form.processing">
                    {{ form.processing ? 'Menyimpan…' : 'Simpan' }}
                </Button>
            </form>
        </CardContent>
    </Card>
</template>
