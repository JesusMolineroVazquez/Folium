//! Las páginas encima de la mesa: cuáles hay, en qué orden y cuáles están elegidas.

/// Hasta dónde se puede deshacer.
const PASOS: usize = 100;

pub struct Mesa<T> {
    /// Cada una, y si está elegida.
    v: Vec<(T, bool)>,
    atras: Vec<Vec<T>>,
    adelante: Vec<Vec<T>>,
    /// Desde dónde se elige con la tecla de mayúsculas.
    ancla: usize,
}
impl<T: Clone> Mesa<T> {
    pub fn nueva(v: Vec<T>) -> Mesa<T> {
        Mesa { v: v.into_iter().map(|t| (t, false)).collect(), atras: vec![], adelante: vec![], ancla: 0 }
    }
    pub fn cuantas(&self) -> usize {
        self.v.len()
    }
    pub fn una(&self, i: usize) -> Option<&T> {
        self.v.get(i).map(|x| &x.0)
    }
    pub fn elegida(&self, i: usize) -> bool {
        self.v.get(i).is_some_and(|x| x.1)
    }
    pub fn cuantas_elegidas(&self) -> usize {
        self.v.iter().filter(|x| x.1).count()
    }
    pub fn todas(&self) -> Vec<T> {
        self.v.iter().map(|x| x.0.clone()).collect()
    }
    pub fn elegidas(&self) -> Vec<T> {
        self.v.iter().filter(|x| x.1).map(|x| x.0.clone()).collect()
    }
    /// Se ha cambiado algo desde que se empezó.
    pub fn tocada(&self) -> bool {
        !self.atras.is_empty()
    }
    pub fn hay_adelante(&self) -> bool {
        !self.adelante.is_empty()
    }
    fn apunta(&mut self) {
        self.atras.push(self.todas());
        if self.atras.len() > PASOS {
            self.atras.remove(0);
        }
        self.adelante.clear();
    }

    // ---- elegir ----

    /// Un clic: solo esa; con `suma`, también las de antes, o la suelta si ya lo estaba; con `hasta`, desde la última que se pulsó.
    pub fn elige(&mut self, i: usize, suma: bool, hasta: bool) {
        if i >= self.v.len() {
            return;
        }
        if !suma {
            self.v.iter_mut().for_each(|x| x.1 = false);
        }
        if hasta {
            let a = self.ancla.min(self.v.len() - 1);
            self.v[a.min(i)..=a.max(i)].iter_mut().for_each(|x| x.1 = true);
        } else {
            self.v[i].1 = !(suma && self.v[i].1);
            self.ancla = i;
        }
    }
    pub fn elige_todas(&mut self, si: bool) {
        self.v.iter_mut().for_each(|x| x.1 = si);
    }

    // ---- cambiar ----

    /// Las pone delante de la que hace el número `i`, elegidas.
    pub fn pone(&mut self, i: usize, v: Vec<T>) {
        if v.is_empty() {
            return;
        }
        self.apunta();
        self.elige_todas(false);
        let i = i.min(self.v.len());
        self.ancla = i;
        self.v.splice(i..i, v.into_iter().map(|t| (t, true)));
    }
    /// Detrás de la última elegida o, si no hay, del final.
    pub fn tras_elegidas(&self) -> usize {
        self.v.iter().rposition(|x| x.1).map_or(self.v.len(), |i| i + 1)
    }
    pub fn quita(&mut self) -> bool {
        if self.cuantas_elegidas() == 0 {
            return false;
        }
        let i = self.v.iter().position(|x| x.1).unwrap();
        self.apunta();
        self.v.retain(|x| !x.1);
        self.ancla = i.min(self.v.len().saturating_sub(1));
        true
    }
    /// Junta las elegidas y las lleva al hueco que hay delante de la que hace el número `i`.
    pub fn lleva(&mut self, i: usize) -> bool {
        let i = i.min(self.v.len());
        let antes: Vec<bool> = self.v.iter().map(|x| x.1).collect();
        let n = antes.iter().filter(|x| **x).count();
        let a = i - antes[..i].iter().filter(|x| **x).count();
        // ya están ahí
        if n == 0 || antes.iter().skip(a).take(n).all(|x| *x) {
            return false;
        }
        self.apunta();
        let (si, mut no): (Vec<_>, Vec<_>) = std::mem::take(&mut self.v).into_iter().partition(|x| x.1);
        no.splice(a..a, si);
        self.v = no;
        self.ancla = a;
        true
    }
    /// Las mueve un sitio.
    pub fn empuja(&mut self, adelante: bool) -> bool {
        let (Some(a), Some(b)) = (self.v.iter().position(|x| x.1), self.v.iter().rposition(|x| x.1)) else { return false };
        if adelante {
            b + 1 < self.v.len() && self.lleva(b + 2)
        } else {
            a > 0 && self.lleva(a - 1)
        }
    }
    /// Cambia las elegidas o, si no hay, todas.
    pub fn cambia(&mut self, f: impl Fn(&mut T)) {
        self.apunta();
        let todas = self.cuantas_elegidas() == 0;
        self.v.iter_mut().filter(|x| todas || x.1).for_each(|x| f(&mut x.0));
    }
    pub fn deshace(&mut self, atras: bool) -> bool {
        let de = if atras { &mut self.atras } else { &mut self.adelante };
        let Some(v) = de.pop() else { return false };
        let ahora = self.todas();
        if atras { &mut self.adelante } else { &mut self.atras }.push(ahora);
        self.v = v.into_iter().map(|t| (t, false)).collect();
        self.ancla = 0;
        true
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn mesa(n: u32) -> Mesa<u32> {
        Mesa::nueva((0..n).collect())
    }
    #[test]
    fn elegir() {
        let mut m = mesa(6);
        m.elige(1, false, false);
        m.elige(3, false, true);
        assert_eq!(m.elegidas(), [1, 2, 3]);
        m.elige(2, true, false);
        m.elige(5, true, false);
        assert_eq!(m.elegidas(), [1, 3, 5]);
        m.elige(0, false, false);
        assert_eq!(m.elegidas(), [0]);
    }
    #[test]
    fn mover_y_quitar() {
        let mut m = mesa(6);
        m.elige(1, false, false);
        m.elige(4, true, false);
        assert!(m.lleva(3));
        assert_eq!((m.todas(), m.elegidas()), (vec![0, 2, 1, 4, 3, 5], vec![1, 4]));
        // dejarlas donde están no es cambiar nada
        assert!(!m.lleva(2) && !m.lleva(3) && !m.lleva(4));
        assert!(m.empuja(true) && m.empuja(true) && !m.empuja(true));
        assert_eq!(m.todas(), [0, 2, 3, 5, 1, 4]);
        assert!(m.empuja(false));
        assert_eq!(m.todas(), [0, 2, 3, 1, 4, 5]);
        assert!(m.quita() && !m.quita());
        assert_eq!(m.todas(), [0, 2, 3, 5]);
        for _ in 0..5 {
            assert!(m.deshace(true));
        }
        assert!(!m.deshace(true) && !m.tocada());
        assert_eq!(m.todas(), [0, 1, 2, 3, 4, 5]);
        assert!(m.deshace(false) && m.tocada());
        assert_eq!(m.todas(), [0, 2, 1, 4, 3, 5]);
    }
    #[test]
    fn poner_y_girar() {
        let mut m = mesa(3);
        m.elige(0, false, false);
        m.pone(m.tras_elegidas(), vec![10, 11]);
        assert_eq!((m.todas(), m.elegidas()), (vec![0, 10, 11, 1, 2], vec![10, 11]));
        m.cambia(|x| *x += 100);
        assert_eq!(m.todas(), [0, 110, 111, 1, 2]);
        m.elige_todas(false);
        m.cambia(|x| *x += 1);
        assert_eq!(m.todas(), [1, 111, 112, 2, 3]);
    }
}
